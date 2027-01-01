package com.synra.app;

import android.os.Bundle;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.content.Intent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import androidx.activity.OnBackPressedCallback;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowInsetsCompat;
import dev.gpui.mobile.GpuiInputActivity;

/** One surface for the entire Rust page. No device data crosses JNI. */
public final class MainActivity extends GpuiInputActivity implements SurfaceHolder.Callback {
    private native void attach();
    private native void surface(Surface surface, float density);
    private native void active(boolean active);
    private native boolean motion(int action, int id, float x, float y);
    private native void key(int key, int action, int modifiers);
    private native void pointer(int action, int button, float x, float y, float dx, float dy, int meta);
    // GPUI measures controls and text together. Keep pointer hit testing in the
    // same space as the surface, including after rotation or split-screen changes.
    private float surfaceScale = 1f;
    private int pressed;
    private int touchId = -1;
    private SurfaceView content;

    private View accessibilityHost;
    private FrameLayout frame;
    @Override public View gpuiA11yHost() { return accessibilityHost; }

    @Override protected void onDestroy() {
        if (accessibilityHost != null && accessibilityHost.getParent() == frame) {
            frame.removeView(accessibilityHost);
        }
        super.onDestroy();
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        new WorkspaceSession(this);
        if (state == null) Intents.receive(this, getIntent());
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        Intents.receive(this, intent);
    }

    // GPUI consumes menu, modal and detail back presses before reaching the root.
    public void backgroundTask() {
        runOnUiThread(() -> {
            if (!isFinishing() && !isDestroyed()) moveTaskToBack(true);
        });
    }

    // The sibling AccessKit host exposes each GPUI control and its click action individually.
    @android.annotation.SuppressLint("ClickableViewAccessibility")
    void mount() {
        if (content != null) return;
        frame = new FrameLayout(this);
        content = new SurfaceView(this);
        content.getHolder().addCallback(this);
        content.setOnTouchListener((view, event) -> mouse(event) || touch(event));
        content.setOnHoverListener((view, event) -> mouse(event));
        content.setOnGenericMotionListener((view, event) -> mouse(event));
        frame.addView(content);
        accessibilityHost = ((SynraApplication) getApplication()).getAccessibilityHost();
        if (accessibilityHost.getParent() instanceof ViewGroup old) old.removeView(accessibilityHost);
        // Same bounds as the surface. All touch input falls through to GPUI.
        frame.addView(accessibilityHost);
        attach();
        setContentView(frame);
        if (getLifecycle().getCurrentState().isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)) active(true);
        // System bars sit over the dark Activity background outside the GPUI surface.
        ViewCompat.setOnApplyWindowInsetsListener(frame, (v, insets) -> {
            Insets safe = insets.getInsets(WindowInsetsCompat.Type.systemBars()
                    | WindowInsetsCompat.Type.displayCutout() | WindowInsetsCompat.Type.ime());
            v.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            return insets;
        });
        getOnBackPressedDispatcher().addCallback(this, new OnBackPressedCallback(true) {
            @Override public void handleOnBackPressed() {
                key(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_DOWN, 0);
                key(KeyEvent.KEYCODE_BACK, KeyEvent.ACTION_UP, 0);
            }
        });
    }

    private boolean mouse(MotionEvent event) {
        if (!event.isFromSource(android.view.InputDevice.SOURCE_MOUSE)) return false;
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_BUTTON_PRESS || action == MotionEvent.ACTION_BUTTON_RELEASE) {
            // The first press and final release also arrive as DOWN/UP.
            return true;
        }
        if (action == MotionEvent.ACTION_DOWN) {
            pressed = event.getButtonState() & 7;
            if (pressed == 0 && event.getButtonState() != 0) return true;
            if (pressed == 0) pressed = MotionEvent.BUTTON_PRIMARY;
        }
        boolean cancel = action == MotionEvent.ACTION_CANCEL;
        if ((action == MotionEvent.ACTION_UP || cancel) && pressed == 0) return true;
        float scale = surfaceScale;
        pointer(cancel ? MotionEvent.ACTION_UP : action, pressed,
                cancel ? -1 : event.getX() / scale, cancel ? -1 : event.getY() / scale,
                event.getAxisValue(MotionEvent.AXIS_HSCROLL),
                event.getAxisValue(MotionEvent.AXIS_VSCROLL), event.getMetaState());
        if (action == MotionEvent.ACTION_UP || cancel) pressed = 0;
        return true;
    }

    // Single-finger controls only. Cancel a tap when a second finger lands.
    private boolean touch(MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            pointer(-1, 0, 0, 0, 0, 0, 0);
            touchId = event.getPointerId(0);
        }
        if (touchId < 0) return true;
        int i = event.findPointerIndex(touchId);
        if (action == MotionEvent.ACTION_POINTER_DOWN || i < 0) action = MotionEvent.ACTION_CANCEL;
        boolean handled = motion(action, touchId, event.getX(Math.max(0, i)), event.getY(Math.max(0, i)));
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) touchId = -1;
        return handled;
    }

    @Override public boolean onKeyDown(int code, KeyEvent event) {
        if (event.isSystem()) return super.onKeyDown(code, event);
        key(code, KeyEvent.ACTION_DOWN, event.getMetaState());
        return true;
    }

    @Override public boolean onKeyUp(int code, KeyEvent event) {
        if (event.isSystem()) return super.onKeyUp(code, event);
        key(code, KeyEvent.ACTION_UP, event.getMetaState());
        return true;
    }

    @Override public void surfaceCreated(SurfaceHolder holder) {
        var metrics = getResources().getDisplayMetrics();
        float readingScale = android.util.TypedValue.applyDimension(
                android.util.TypedValue.COMPLEX_UNIT_SP, 16, metrics) / 16;
        // Leave room for the navigation bar and the four touch targets in a narrow pane.
        float widthLimit = holder.getSurfaceFrame().width() / 300f;
        surfaceScale = Math.max(metrics.density, Math.min(readingScale, widthLimit));
        surface(holder.getSurface(), surfaceScale);
    }
    @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        surfaceCreated(holder);
    }
    @Override public void surfaceDestroyed(SurfaceHolder holder) { surface(null, 1); }
    @Override protected void onResume() { super.onResume(); if (content != null) active(true); }
    @Override protected void onPause() { if (content != null) active(false); super.onPause(); }
}
