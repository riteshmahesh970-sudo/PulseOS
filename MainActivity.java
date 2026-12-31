
package dev.pulseos.lab;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.webkit.*;
import android.widget.Toast;
import java.io.*;
import android.util.Base64;

public class MainActivity extends Activity {
    private WebView web;
    private ValueCallback<Uri[]> picker;
    private String pending;
    private void status(String message) {
        runOnUiThread(() -> Toast.makeText(this, message, Toast.LENGTH_LONG).show());
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        web = new WebView(this);
        web.setBackgroundColor(0xff0a0e14);
        setContentView(web);
        web.setOnApplyWindowInsetsListener((v, insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets;
        });
        web.requestApplyInsets();
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(true);
        settings.setBlockNetworkLoads(true);
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest r) {
                return true;
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> result, FileChooserParams params) {
                if (picker != null) picker.onReceiveValue(null);
                picker = result;
                Intent choose = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
                try { startActivityForResult(choose, 20); }
                catch (RuntimeException e) { picker = null; result.onReceiveValue(null); status("File picker unavailable"); }
                return true;
            }
        });
        web.addJavascriptInterface(new Exports(), "PulseFiles");
        try (InputStream input = getAssets().open("index.html");
             ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buf = new byte[8192];
            for (int n; (n = input.read(buf)) != -1;) out.write(buf, 0, n);
            web.loadDataWithBaseURL("https://pulseos.invalid/",out.toString("UTF-8"),"text/html","UTF-8",null);
        } catch (IOException e) { status("Could not open the bundled app"); }
    }
    public final class Exports {
        @JavascriptInterface public void save(String filename, String data64) {
            if (data64 == null || data64.length()>100000 || filename==null || !filename.matches("[a-zA-Z0-9_-]{1,100}\\.(vdb|log|mini)")) {
                status("Export is too large or filename is invalid"); return;
            }
            runOnUiThread(() -> {
                if (pending != null) return;
                pending = data64;
                Intent save = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("application/octet-stream").putExtra(Intent.EXTRA_TITLE,filename);
                try { startActivityForResult(save,21); }
                catch (RuntimeException e) { pending=null;status("File saver unavailable"); }
            });
        }
    }
    @Override protected void onActivityResult(int request, int code, Intent data) {
        super.onActivityResult(request,code,data);
        Uri uri = code==RESULT_OK && data!=null ? data.getData():null;
        final Uri file = uri!=null && "content".equals(uri.getScheme()) ? uri:null;
        if(request==20 && picker!=null) { picker.onReceiveValue(file==null?null:new Uri[]{file});picker=null; }
        if(request==21) {
            final String content=pending;
            pending=null;
            if(file!=null && content!=null) new Thread(() -> {
                try {
                    try(OutputStream stream=getContentResolver().openOutputStream(file,"wt")) {
                        if(stream==null) throw new IOException();
                        stream.write(Base64.decode(content, Base64.DEFAULT));
                    }
                    status("Saved file");
                } catch(IOException | RuntimeException e) { status("Unable to save file"); }
            }).start();
        }
    }
    @Override public void onBackPressed() {
        if(web.canGoBack()) web.goBack(); else super.onBackPressed();
    }
    @Override protected void onDestroy(){
        web.removeJavascriptInterface("PulseFiles");web.destroy();super.onDestroy();
    }
}
