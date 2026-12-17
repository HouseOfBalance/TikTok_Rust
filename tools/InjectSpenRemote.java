import com.reandroid.arsc.chunk.xml.AndroidManifestBlock;
import com.reandroid.arsc.chunk.xml.ResXmlAttribute;
import com.reandroid.arsc.chunk.xml.ResXmlElement;
import com.reandroid.arsc.value.ValueType;
import java.io.File;

public class InjectSpenRemote {
    private static final int ID_NAME = 0x01010003;
    private static final int ID_RESOURCE = 0x01010025;
    private static final String TEMP_REF = "tiktok.rust.spen.ref";
    private static final String MAIN_ACTIVITY = "com.ss.android.ugc.aweme.main.MainActivity";
    private static final String REMOTE_ACTION = "com.samsung.android.support.REMOTE_ACTION";

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("Usage: InjectSpenRemote AndroidManifest.xml");
        }
        File file = new File(args[0]);
        AndroidManifestBlock manifest = AndroidManifestBlock.load(file);
        ResXmlElement app = manifest.getApplicationElement();
        if (app == null) {
            throw new IllegalStateException("Missing <application> element");
        }

        int resId = 0;
        for (ResXmlElement meta : app.listElements("meta-data")) {
            ResXmlAttribute name = meta.searchAttributeByResourceId(ID_NAME);
            if (name != null && TEMP_REF.equals(name.getValueString())) {
                ResXmlAttribute res = meta.searchAttributeByResourceId(ID_RESOURCE);
                if (res == null || res.getData() == 0) {
                    throw new IllegalStateException("Missing resource ID on " + TEMP_REF);
                }
                resId = res.getData();
                meta.removeSelf();
                break;
            }
        }
        if (resId == 0) {
            throw new IllegalStateException("Temp metadata " + TEMP_REF + " not found");
        }

        ResXmlElement activity = manifest.getActivity(MAIN_ACTIVITY, false);
        if (activity == null) {
            throw new IllegalStateException("Activity not found: " + MAIN_ACTIVITY);
        }

        ResXmlElement filter = activity.newElement("intent-filter");
        ResXmlElement action = filter.newElement("action");
        action.getOrCreateAndroidAttribute("name", ID_NAME).setValueAsString(REMOTE_ACTION);

        ResXmlElement meta = activity.newElement("meta-data");
        meta.getOrCreateAndroidAttribute("name", ID_NAME).setValueAsString(REMOTE_ACTION);
        ResXmlAttribute resAttr = meta.getOrCreateAndroidAttribute("resource", ID_RESOURCE);
        resAttr.setValueType(ValueType.REFERENCE);
        resAttr.setData(resId);

        manifest.refreshFull();
        manifest.writeBytes(file);
        System.out.printf("Injected %s (resource=0x%08x) into %s%n", REMOTE_ACTION, resId, MAIN_ACTIVITY);
    }
}
