"""The life of fragments for check.py: ATL's Activity and FragmentTransaction as far as lifecycle() of apply.py changes
them, and an app that hears of its own state from a fragment, as those with androidx of 2019 to 2021 do."""


def passed_on(name, args="", given=""):
    """A method of ATL's Activity that tells every fragment, too."""
    return ('\tprotected void %s(%s) {\n\t\tSlog.i(TAG, "- %s - yay!");\n\n\t\tfor (Fragment fragment : fragments) {\n'
            "\t\t\tfragment.%s(%s);\n\t\t}\n\t}\n" % (name, args, name, name, given))


TREE = {
    "android/os/Bundle.java": "package android.os; public class Bundle {}",
    "android/view/View.java": "package android.view; public class View {}",
    "android/app/Activity.java": """package android.app;
import android.os.Bundle;
import java.util.ArrayList;
import java.util.List;
public class Activity extends android.content.Context {
	static class Slog { static void i(String tag, String said) {} }
	static final String TAG = "Activity";
	List<Fragment> fragments = new ArrayList<>();
	public FragmentTransaction beginTransaction() { return new FragmentTransaction(this); }
	protected void onPostCreate(Bundle savedInstanceState) {
		Slog.i(TAG, "- onPostCreate - yay!");
		return;
	}
""" + passed_on("onCreate", "Bundle savedInstanceState", "savedInstanceState") + "".join(
        passed_on(name) for name in ("onStart", "onResume", "onPause", "onStop", "onDestroy")) + """	public void runOnUiThread(Runnable r) {}
	public void requestPermissions(String[] permissions, int requestCode) {
		throw new UnsupportedOperationException();
	}
	public boolean shouldShowRequestPermissionRationale(String permission) {
		return false;
	}
}""",
    "android/app/Fragment.java": """package android.app;
import android.os.Bundle;
public class Fragment {
	Activity activity;
	android.view.View view;
	public void onAttach(Activity activity) {}
	public void onCreate(Bundle b) {}
	public void onViewCreated(android.view.View v, Bundle b) {}
	public void onActivityCreated(Bundle b) {}
	public void onStart() {}
	public void onResume() {}
	public void onPause() {}
	public void onStop() {}
	public void onDestroy() {}
}""",
    "android/app/FragmentTransaction.java": """package android.app;
public class FragmentTransaction {
	private final Activity activity;
	FragmentTransaction(Activity activity) { this.activity = activity; }
	public void add(Fragment fragment) {
		fragment.activity = activity;
		activity.fragments.add(fragment);
		fragment.onAttach(activity);
		fragment.onCreate(null);
		fragment.onViewCreated(fragment.view, null);
		fragment.onActivityCreated(null);
		fragment.onStart();
		fragment.onResume();
	}
}""",
}

# what the fragments hear: (c)reated, (s)tarted, (r)esumed, (p)aused, s(t)opped; | after the app's onCreate, and around a
# fragment that comes when the app is on the screen
PROBE = """
import android.app.Activity; import android.app.Fragment; import android.os.Bundle;
public class Life extends Activity {
	final StringBuilder s = new StringBuilder();
	class Told extends Fragment {
		public void onActivityCreated(Bundle b) { s.append("c"); }
		public void onStart() { s.append("s"); }
		public void onResume() { s.append("r"); }
		public void onPause() { s.append("p"); }
		public void onStop() { s.append("t"); }
	}
	protected void onCreate(Bundle b) {
		super.onCreate(b);
		beginTransaction().add(new Told());
		s.append("|");
	}
	String lived() {
		onCreate(null); onPostCreate(null); onStart(); onResume();
		s.append("|");
		beginTransaction().add(new Told());
		s.append("|");
		onPause(); onStop(); onDestroy();
		return s.toString();
	}
}"""
SAID = "F |csr|csr|pptt"
