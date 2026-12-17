//! Android APK Signature Scheme v2 (API 24+).
//! https://source.android.com/docs/security/features/apksigning/v2
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    elliptic_curve::zeroize::Zeroizing,
    pkcs8::{
        der::{asn1::AnyRef, Encode, Tag},
        EncodePublicKey,
    },
};
use rand_core::OsRng;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs::{self, File},
    io::{ErrorKind, Read, Seek, SeekFrom, Write},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn load_key(path: &Path) -> Result<SigningKey> {
    match File::open(path) {
        Ok(mut file) => {
            let mut bytes = Zeroizing::new([0; 32]);
            if file.metadata()?.len() != 32 {
                return Err("invalid signing key length (expected 32 raw bytes)".into());
            }
            file.read_exact(&mut *bytes)?;
            SigningKey::from_slice(&*bytes).map_err(|_| "invalid P-256 signing key".into())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let key = SigningKey::random(&mut OsRng);
            let mut options = File::options();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(path)?;
            file.write_all(&Zeroizing::new(key.to_bytes())[..])?;
            file.sync_all()?;
            Ok(key)
        }
        Err(e) => Err(e.into()),
    }
}

// The entire certificate identifies an Android update signer. Keep these fields
// constant and use deterministic ECDSA so the same key yields identical DER.
fn certificate(key: &SigningKey, spki: &[u8]) -> Result<Vec<u8>> {
    fn der(tag: Tag, parts: &[&[u8]]) -> Result<Vec<u8>> {
        AnyRef::new(tag, &parts.concat())
            .and_then(|v| v.to_der())
            .map_err(|_| "failed to encode X.509 certificate".into())
    }
    let algorithm = der(
        Tag::Sequence,
        &[b"\x06\x08\x2a\x86\x48\xce\x3d\x04\x03\x02"],
    )?; // ecdsa-with-SHA256
    let cn = der(
        Tag::Sequence,
        &[
            b"\x06\x03\x55\x04\x03",
            &der(Tag::Utf8String, &[b"Local APK"])?,
        ],
    )?;
    let name = der(Tag::Sequence, &[&der(Tag::Set, &[&cn])?])?;
    let validity = der(
        Tag::Sequence,
        &[
            &der(Tag::UtcTime, &[b"200101000000Z"])?,
            &der(Tag::GeneralizedTime, &[b"21200101000000Z"])?,
        ],
    )?;
    let tbs = der(
        Tag::Sequence,
        &[b"\x02\x01\x01", &algorithm, &name, &validity, &name, spki],
    )?;
    let signature: Signature = key.sign(&tbs);
    let bits = der(Tag::BitString, &[&[0], signature.to_der().as_bytes()])?;
    der(Tag::Sequence, &[&tbs, &algorithm, &bits])
}

fn signing_block(key: &SigningKey, hash: &[u8; 32]) -> Result<Vec<u8>> {
    fn field(bytes: &[u8]) -> Vec<u8> {
        [&(bytes.len() as u32).to_le_bytes()[..], bytes].concat()
    }
    fn algorithm_record(bytes: &[u8]) -> Vec<u8> {
        let ecdsa_sha256 = 0x0201u32.to_le_bytes();
        field(&field(&[&ecdsa_sha256[..], &field(bytes)].concat()))
    }
    let public = p256::PublicKey::from(key.verifying_key())
        .to_public_key_der()
        .map_err(|_| "invalid public key")?;
    let cert = certificate(key, public.as_bytes())?;
    let signed_data = [algorithm_record(hash), field(&field(&cert)), field(&[])].concat();
    let signature: Signature = key.sign(&signed_data);
    let signer = [
        field(&signed_data),
        algorithm_record(signature.to_der().as_bytes()),
        field(public.as_bytes()),
    ]
    .concat();
    let signers = field(&field(&signer));
    let mut pair = (4 + signers.len() as u64).to_le_bytes().to_vec();
    pair.extend(0x7109871au32.to_le_bytes());
    pair.extend(signers);
    let size = (pair.len() as u64 + 24).to_le_bytes();
    Ok([&size[..], &pair, &size, b"APK Sig Block 42"].concat())
}

fn digest(mut input: impl Read, sections: [u32; 3], buf: &mut [u8]) -> Result<[u8; 32]> {
    const CHUNK: u32 = 1 << 20;
    let count: u32 = sections.iter().map(|n| n.div_ceil(CHUNK)).sum();
    let mut root = Sha256::new()
        .chain_update([0x5a])
        .chain_update(count.to_le_bytes());
    for mut len in sections {
        while len != 0 {
            let mut chunk = len.min(CHUNK);
            len -= chunk;
            let mut hash = Sha256::new()
                .chain_update([0xa5])
                .chain_update(chunk.to_le_bytes());
            while chunk != 0 {
                let n = buf.len().min(chunk as usize);
                input.read_exact(&mut buf[..n])?;
                hash.update(&buf[..n]);
                chunk -= n as u32;
            }
            root.update(hash.finalize());
        }
    }
    Ok(root.finalize().into())
}

/// Sign a finished unsigned ZIP32 APK opened for reading and writing.
pub fn sign(file: &mut File, key: &Path) -> Result<()> {
    let len = file.metadata()?.len();
    let mut buf = vec![0; len.min(22 + u16::MAX as u64) as usize];
    file.seek(SeekFrom::End(-(buf.len() as i64)))?;
    file.read_exact(&mut buf)?;
    let at = buf
        .windows(22)
        .enumerate()
        .rfind(|(i, w)| {
            w.starts_with(b"PK\x05\x06")
                && i + 22 + u16::from_le_bytes([w[20], w[21]]) as usize == buf.len()
        })
        .ok_or("missing ZIP end record")?
        .0;
    let end = &buf[at..];
    let directory_size = u32::from_le_bytes(end[12..16].try_into()?);
    let start = u32::from_le_bytes(end[16..20].try_into()?);
    let end_size = end.len() as u32;
    if end[4..8] != [0; 4]
        || end[8..10] != end[10..12]
        || u64::from(start) + u64::from(directory_size) + u64::from(end_size) != len
    {
        return Err("expected a single-disk ZIP32 APK".into());
    }

    // The unsigned end record contains exactly the offset required for hashing.
    let key = load_key(key)?;
    file.rewind()?;
    let hash = digest(&mut *file, [start, directory_size, end_size], &mut buf)?;
    let block = signing_block(&key, &hash)?;
    let new_start = start
        .checked_add(block.len() as u32)
        .ok_or("APK requires ZIP64")?;

    // Make room for the signing block by copying the ZIP tail backwards.
    let mut pos = len;
    while pos > u64::from(start) {
        let n = (pos - u64::from(start)).min(buf.len() as u64) as usize;
        pos -= n as u64;
        file.seek(SeekFrom::Start(pos))?;
        file.read_exact(&mut buf[..n])?;
        file.seek(SeekFrom::Start(pos + block.len() as u64))?;
        file.write_all(&buf[..n])?;
    }
    file.seek(SeekFrom::Start(pos))?;
    file.write_all(&block)?;
    file.seek(SeekFrom::Start(
        u64::from(new_start) + u64::from(directory_size) + 16,
    ))?;
    file.write_all(&new_start.to_le_bytes())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn digest_splits_at_one_mib_and_at_both_zip_boundaries() {
        let mut input = vec![b'x'; 1048577];
        input.extend([b'y'; 53]);
        input.extend([b'z'; 22]);
        let hash = digest(input.as_slice(), [1048577, 53, 22], &mut [0; 1000]).unwrap();
        let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            hex,
            "6d0ff4f4e263b26f6a288c2d38db67a333b52cf86cd717c985f4e9524eec238c"
        );
    }

    #[test]
    fn preserves_zip_comment_and_reuses_identity_without_replacing_invalid_key() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("apk-sign-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let apk = dir.join("test.apk");
        let key = dir.join("signing.key");
        let make_apk = || -> Result<Vec<u8>> {
            let mut f = File::options()
                .create(true)
                .write(true)
                .read(true)
                .truncate(true)
                .open(&apk)?;
            f.write_all(b"PK\x05\x06")?;
            f.write_all(&[0; 16])?;
            f.write_all(b"\x05\0hello")?;
            sign(&mut f, &key)?;
            Ok(fs::read(&apk)?)
        };
        let signed = make_apk()?;
        let eocd = signed.len() - 27;
        assert_eq!(&signed[eocd - 16..eocd], b"APK Sig Block 42");
        assert_eq!(&signed[eocd + 16..eocd + 20], &(eocd as u32).to_le_bytes());
        assert!(signed.ends_with(b"hello"));
        assert_eq!(make_apk()?, signed);
        fs::write(&key, b"invalid")?;
        assert!(make_apk().is_err());
        assert_eq!(fs::read(&key)?, b"invalid");
        fs::remove_file(apk)?;
        fs::remove_file(key)?;
        fs::remove_dir(dir)?;
        Ok(())
    }
}
