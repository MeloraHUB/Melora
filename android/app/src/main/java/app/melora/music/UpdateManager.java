package app.melora.music;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import java.util.Locale;

final class UpdateManager {
    private static final String RELEASE_API =
            "https://api.github.com/repos/MeloraHUB/Melora/releases/latest";
    private static final long MAX_APK_BYTES = 400L * 1024L * 1024L;

    private UpdateManager() {}

    static void check(Activity activity) {
        Toast.makeText(activity, activity.getString(R.string.update_checking), Toast.LENGTH_SHORT).show();
        new Thread(() -> {
            try {
                JSONObject release = json(RELEASE_API);
                String version = release.getString("tag_name").replaceFirst("^[vV]", "");
                String current = activity.getPackageManager()
                        .getPackageInfo(activity.getPackageName(), 0).versionName;
                if (compare(version, current) <= 0) {
                    toast(activity, activity.getString(R.string.update_up_to_date));
                    return;
                }

                JSONArray assets = release.getJSONArray("assets");
                String apkName = "Melora-" + version + "-android.apk";
                String apkUrl = null;
                String sumsUrl = null;
                long apkSize = 0;
                for (int i = 0; i < assets.length(); i++) {
                    JSONObject asset = assets.getJSONObject(i);
                    String name = asset.getString("name");
                    if (apkName.equals(name)) {
                        apkUrl = asset.getString("browser_download_url");
                        apkSize = asset.getLong("size");
                    } else if ("SHA256SUMS.txt".equals(name)) {
                        sumsUrl = asset.getString("browser_download_url");
                    }
                }
                if (apkUrl == null || sumsUrl == null || apkSize <= 0 || apkSize > MAX_APK_BYTES) {
                    throw new IllegalStateException("The release APK or SHA256SUMS.txt is missing.");
                }
                String expected = checksum(downloadText(sumsUrl), apkName);
                if (expected == null) throw new IllegalStateException("No SHA-256 entry for " + apkName);

                File dir = new File(activity.getExternalFilesDir(null), "updates");
                if (!dir.exists() && !dir.mkdirs()) throw new IllegalStateException("Cannot create update folder.");
                File apk = new File(dir, apkName);
                if (!apk.isFile() || apk.length() != apkSize || !expected.equals(sha256(apk))) {
                    toast(activity, activity.getString(R.string.update_downloading));
                    download(apkUrl, apk, apkSize);
                }
                if (!expected.equals(sha256(apk))) {
                    // A corrupt or intercepted download is never passed to PackageInstaller.
                    //noinspection ResultOfMethodCallIgnored
                    apk.delete();
                    throw new SecurityException("The downloaded APK failed SHA-256 verification.");
                }
                activity.runOnUiThread(() -> install(activity, apk));
            } catch (Exception error) {
                android.util.Log.e("MeloraUpdate", "Update check failed", error);
                toast(activity, activity.getString(R.string.update_error, error.getMessage()));
            }
        }, "melora-update-check").start();
    }

    private static void install(Activity activity, File apk) {
        if (Build.VERSION.SDK_INT >= 26 && !activity.getPackageManager().canRequestPackageInstalls()) {
            Toast.makeText(activity, activity.getString(R.string.update_allow_install),
                    Toast.LENGTH_LONG).show();
            Intent settings = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + activity.getPackageName()));
            activity.startActivity(settings);
            return;
        }
        try {
            PackageInstaller installer = activity.getPackageManager().getPackageInstaller();
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            int sessionId = installer.createSession(params);
            try (PackageInstaller.Session session = installer.openSession(sessionId);
                    InputStream input = new FileInputStream(apk);
                    OutputStream output = session.openWrite("melora-update.apk", 0, apk.length())) {
                byte[] buffer = new byte[64 * 1024];
                int count;
                while ((count = input.read(buffer)) != -1) output.write(buffer, 0, count);
                session.fsync(output);
                Intent result = new Intent(activity, UpdateReceiver.class);
                int flags = PendingIntent.FLAG_UPDATE_CURRENT;
                if (Build.VERSION.SDK_INT >= 31) flags |= PendingIntent.FLAG_MUTABLE;
                PendingIntent callback = PendingIntent.getBroadcast(activity, sessionId, result, flags);
                session.commit(callback.getIntentSender());
            }
            Toast.makeText(activity, activity.getString(R.string.update_ready),
                    Toast.LENGTH_LONG).show();
        } catch (Exception error) {
            android.util.Log.e("MeloraUpdate", "Could not start package installation", error);
            Toast.makeText(activity, activity.getString(R.string.update_install_error, error.getMessage()),
                    Toast.LENGTH_LONG).show();
        }
    }

    private static JSONObject json(String address) throws Exception {
        HttpURLConnection connection = connect(address);
        try (InputStream input = connection.getInputStream()) {
            return new JSONObject(readText(input));
        } finally { connection.disconnect(); }
    }

    private static String downloadText(String address) throws Exception {
        HttpURLConnection connection = connect(address);
        try (InputStream input = connection.getInputStream()) {
            return readText(input);
        } finally { connection.disconnect(); }
    }

    private static String readText(InputStream input) throws Exception {
        java.io.ByteArrayOutputStream output = new java.io.ByteArrayOutputStream();
        byte[] buffer = new byte[16 * 1024];
        int count;
        while ((count = input.read(buffer)) != -1) output.write(buffer, 0, count);
        return output.toString("UTF-8");
    }

    private static HttpURLConnection connect(String address) throws Exception {
        HttpURLConnection connection = (HttpURLConnection) new URL(address).openConnection();
        connection.setConnectTimeout(12000);
        connection.setReadTimeout(30000);
        connection.setRequestProperty("Accept", "application/vnd.github+json");
        connection.setRequestProperty("User-Agent", "Melora-Android");
        connection.setInstanceFollowRedirects(true);
        int status = connection.getResponseCode();
        if (status < 200 || status >= 300) {
            connection.disconnect();
            throw new IllegalStateException("GitHub returned HTTP " + status);
        }
        return connection;
    }

    private static void download(String address, File target, long expectedSize) throws Exception {
        HttpURLConnection connection = connect(address);
        File part = new File(target.getParentFile(), target.getName() + ".part");
        try (InputStream input = connection.getInputStream(); FileOutputStream output = new FileOutputStream(part)) {
            byte[] buffer = new byte[64 * 1024];
            long total = 0;
            int count;
            while ((count = input.read(buffer)) != -1) {
                total += count;
                if (total > MAX_APK_BYTES || total > expectedSize) throw new IllegalStateException("APK exceeds the published size.");
                output.write(buffer, 0, count);
            }
            output.getFD().sync();
            if (total != expectedSize) throw new IllegalStateException("APK download was incomplete.");
        } finally { connection.disconnect(); }
        if (!part.renameTo(target)) {
            //noinspection ResultOfMethodCallIgnored
            part.delete();
            throw new IllegalStateException("Could not finalize the APK download.");
        }
    }

    private static String checksum(String sums, String wanted) {
        for (String line : sums.split("\\R")) {
            String[] fields = line.trim().split("\\s+");
            if (fields.length >= 2 && fields[0].matches("(?i)[0-9a-f]{64}")
                    && fields[fields.length - 1].replaceFirst("^\\*", "").equals(wanted)) {
                return fields[0].toLowerCase(Locale.ROOT);
            }
        }
        return null;
    }

    private static String sha256(File file) throws Exception {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        try (InputStream input = new FileInputStream(file)) {
            byte[] buffer = new byte[64 * 1024];
            int count;
            while ((count = input.read(buffer)) != -1) digest.update(buffer, 0, count);
        }
        StringBuilder result = new StringBuilder(64);
        for (byte value : digest.digest()) result.append(String.format(Locale.ROOT, "%02x", value & 0xff));
        return result.toString();
    }

    private static int compare(String left, String right) {
        String[] a = left.split("[.+-]"), b = (right == null ? "0.0.0" : right).split("[.+-]");
        for (int i = 0; i < Math.max(a.length, b.length); i++) {
            int x = i < a.length ? number(a[i]) : 0;
            int y = i < b.length ? number(b[i]) : 0;
            if (x != y) return Integer.compare(x, y);
        }
        return 0;
    }

    private static int number(String value) {
        try { return Integer.parseInt(value); } catch (NumberFormatException ignored) { return 0; }
    }

    private static void toast(Activity activity, String message) {
        activity.runOnUiThread(() -> Toast.makeText(activity, message, Toast.LENGTH_LONG).show());
    }
}
