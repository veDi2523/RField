package com.rfield.dashboard;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.DialogInterface;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.location.LocationManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Message;
import android.provider.Settings;
import android.util.Log;
import android.view.View;
import android.view.Window;
import android.webkit.GeolocationPermissions;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.PrintWriter;
import java.io.StringWriter;

public class MainActivity extends Activity {
    private static final String TAG = "RField";
    private static final String APP_URL = "https://vedi2523.github.io/RField/#/";
    private static final String APP_HOST = "vedi2523.github.io";

    private WebView webView;
    private GeolocationPermissions.Callback pendingGeoCallback;
    private String pendingGeoOrigin;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        try {
            Window window = getWindow();
            if (window != null) {
                window.setStatusBarColor(Color.parseColor("#6366F1"));
            }

            webView = new WebView(this);
            webView.setFitsSystemWindows(true);
            webView.setOverScrollMode(View.OVER_SCROLL_NEVER);
            setContentView(webView);

            WebSettings settings = webView.getSettings();
            settings.setJavaScriptEnabled(true);
            settings.setDomStorageEnabled(true);
            settings.setGeolocationEnabled(true);
            settings.setLoadWithOverviewMode(true);
            settings.setUseWideViewPort(true);
            settings.setCacheMode(WebSettings.LOAD_DEFAULT);
            settings.setSupportMultipleWindows(true);
            settings.setJavaScriptCanOpenWindowsAutomatically(true);
            settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);

            webView.setWebViewClient(new WebViewClient() {
                @Override
                public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                    return request != null && handleUri(request.getUrl());
                }

                @Override
                @SuppressWarnings("deprecation")
                public boolean shouldOverrideUrlLoading(WebView view, String url) {
                    return safeHandleUrl(url);
                }

                @Override
                public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                    Log.e(TAG, "WebView renderer gone (didCrash=" + (Build.VERSION.SDK_INT >= 26 && detail != null && detail.didCrash()) + ")");
                    if (webView != null) {
                        try {
                            webView.destroy();
                        } catch (Throwable ignored) {
                        }
                        webView = null;
                    }
                    TextView tv = new TextView(MainActivity.this);
                    tv.setPadding(40, 80, 40, 40);
                    tv.setTextColor(Color.parseColor("#0F172A"));
                    tv.setBackgroundColor(Color.WHITE);
                    tv.setTextSize(15f);
                    tv.setText("Display engine restarted due to low memory. Tap to reload.");
                    tv.setOnClickListener(new View.OnClickListener() {
                        @Override
                        public void onClick(View v) {
                            recreate();
                        }
                    });
                    setContentView(tv);
                    return true;
                }
            });

            // Handle target="_blank" links (e.g., Directions button) and geolocation prompt safely
            webView.setWebChromeClient(new WebChromeClient() {
                @Override
                public void onGeolocationPermissionsShowPrompt(String origin, GeolocationPermissions.Callback callback) {
                    if (hasLocationPermission()) {
                        if (callback != null) {
                            callback.invoke(origin, true, false);
                        }
                    } else {
                        pendingGeoOrigin = origin;
                        pendingGeoCallback = callback;
                        requestLocationPermissionIfNeeded();
                    }
                }

                @Override
                public boolean onCreateWindow(WebView view, boolean isDialog, boolean isUserGesture, Message resultMsg) {
                    try {
                        WebView.HitTestResult result = view.getHitTestResult();
                        if (result != null && result.getExtra() != null) {
                            safeHandleUrl(result.getExtra());
                            return false;
                        }
                        final WebView tempView = new WebView(view.getContext());
                        tempView.setWebViewClient(new WebViewClient() {
                            @Override
                            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest request) {
                                if (request != null) {
                                    handleUri(request.getUrl());
                                }
                                v.post(new Runnable() {
                                    @Override
                                    public void run() {
                                        try {
                                            v.destroy();
                                        } catch (Throwable ignored) {
                                        }
                                    }
                                });
                                return true;
                            }

                            @Override
                            @SuppressWarnings("deprecation")
                            public boolean shouldOverrideUrlLoading(WebView v, String url) {
                                safeHandleUrl(url);
                                v.post(new Runnable() {
                                    @Override
                                    public void run() {
                                        try {
                                            v.destroy();
                                        } catch (Throwable ignored) {
                                        }
                                    }
                                });
                                return true;
                            }
                        });
                        WebView.WebViewTransport transport = (WebView.WebViewTransport) resultMsg.obj;
                        transport.setWebView(tempView);
                        resultMsg.sendToTarget();
                        return true;
                    } catch (Throwable t) {
                        Log.e(TAG, "onCreateWindow error", t);
                        return false;
                    }
                }
            });

            webView.addJavascriptInterface(new AndroidLocationBridge(), "AndroidLocation");
            requestLocationPermissionIfNeeded();
            // Clear stale HTTP asset cache (keeps localStorage/offline consumer data intact)
            webView.clearCache(true);
            webView.loadUrl(APP_URL);
        } catch (Throwable t) {
            Log.e(TAG, "Startup crash caught", t);
            showErrorScreen(t);
        }
    }

    private class AndroidLocationBridge {
        @JavascriptInterface
        public boolean isLocationEnabled() {
            try {
                LocationManager lm = (LocationManager) getSystemService(Context.LOCATION_SERVICE);
                if (lm == null) return false;
                return lm.isProviderEnabled(LocationManager.GPS_PROVIDER)
                        || lm.isProviderEnabled(LocationManager.NETWORK_PROVIDER);
            } catch (Throwable t) {
                return false;
            }
        }

        @JavascriptInterface
        public void promptEnableLocation() {
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    if (!hasLocationPermission()) {
                        requestLocationPermissionIfNeeded();
                        return;
                    }
                    if (!isLocationEnabled()) {
                        new AlertDialog.Builder(MainActivity.this)
                            .setTitle("Turn on Location")
                            .setMessage("Location / GPS is currently turned off. Turn it on to see your position on the map.")
                            .setPositiveButton("Turn On", new DialogInterface.OnClickListener() {
                                @Override
                                public void onClick(DialogInterface dialog, int which) {
                                    try {
                                        startActivity(new Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS));
                                    } catch (ActivityNotFoundException e) {
                                        Toast.makeText(MainActivity.this, "Open phone Settings to enable Location", Toast.LENGTH_SHORT).show();
                                    }
                                }
                            })
                            .setNegativeButton("Cancel", null)
                            .show();
                    }
                }
            });
        }
    }

    private boolean hasLocationPermission() {
        if (Build.VERSION.SDK_INT < 23) {
            return true;
        }
        return checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED
                || checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) == PackageManager.PERMISSION_GRANTED;
    }

    private void requestLocationPermissionIfNeeded() {
        try {
            if (Build.VERSION.SDK_INT >= 23 && !hasLocationPermission()) {
                requestPermissions(new String[]{
                    Manifest.permission.ACCESS_FINE_LOCATION,
                    Manifest.permission.ACCESS_COARSE_LOCATION
                }, 1001);
            }
        } catch (Throwable ignored) {
        }
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == 1001) {
            boolean granted = hasLocationPermission();
            if (pendingGeoCallback != null) {
                pendingGeoCallback.invoke(pendingGeoOrigin, granted, false);
                pendingGeoCallback = null;
                pendingGeoOrigin = null;
            }
            if (granted && webView != null) {
                webView.evaluateJavascript(
                    "window.LeafletBridge && window.LeafletBridge.startUserLocation && window.LeafletBridge.startUserLocation();",
                    null
                );
            }
        }
    }

    private void showErrorScreen(Throwable t) {
        StringWriter sw = new StringWriter();
        t.printStackTrace(new PrintWriter(sw));
        ScrollView scroll = new ScrollView(this);
        TextView tv = new TextView(this);
        tv.setPadding(32, 64, 32, 32);
        tv.setTextColor(Color.parseColor("#B91C1C"));
        tv.setBackgroundColor(Color.WHITE);
        tv.setTextSize(13f);
        tv.setTextIsSelectable(true);
        tv.setText("RField failed to start:\n\n" + sw.toString());
        scroll.addView(tv);
        setContentView(scroll);
    }

    private boolean safeHandleUrl(String url) {
        if (url == null || url.isEmpty()) {
            return false;
        }
        try {
            return handleUri(Uri.parse(url));
        } catch (Throwable t) {
            Log.e(TAG, "Invalid URL: " + url, t);
            return false;
        }
    }

    private boolean handleUri(Uri uri) {
        if (uri == null) {
            return false;
        }
        String scheme = uri.getScheme() != null ? uri.getScheme().toLowerCase() : "";
        String host = uri.getHost() != null ? uri.getHost().toLowerCase() : "";

        // Open phone dialer for tel: links
        if ("tel".equals(scheme)) {
            Intent dialIntent = new Intent(Intent.ACTION_DIAL, uri);
            try {
                startActivity(dialIntent);
            } catch (ActivityNotFoundException e) {
                Toast.makeText(this, "No phone app found", Toast.LENGTH_SHORT).show();
            }
            return true;
        }

        // Open external schemes (mailto:, geo:, intent:, etc.)
        if (!"http".equals(scheme) && !"https".equals(scheme)) {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, uri));
            } catch (ActivityNotFoundException e) {
                Toast.makeText(this, "No app available to open link", Toast.LENGTH_SHORT).show();
            }
            return true;
        }

        // Keep our GitHub Pages app inside the WebView
        if (APP_HOST.equalsIgnoreCase(host)) {
            return false;
        }

        // Open external URLs (like Google Maps Directions) in the native app/browser
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, uri));
        } catch (ActivityNotFoundException e) {
            Toast.makeText(this, "No app available to open link", Toast.LENGTH_SHORT).show();
        }
        return true;
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (webView != null && webView.canGoBack()) {
            webView.goBack();
        } else {
            super.onBackPressed();
        }
    }

    @Override
    protected void onDestroy() {
        if (webView != null) {
            try {
                webView.destroy();
            } catch (Throwable ignored) {
            }
            webView = null;
        }
        super.onDestroy();
    }
}
