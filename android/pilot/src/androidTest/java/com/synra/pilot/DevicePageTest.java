package com.synra.pilot;

import static org.junit.Assert.*;

import android.app.UiAutomation;
import android.graphics.Rect;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import org.junit.Test;

/** Exercise the real SurfaceView, AccessKit adapter and multi-stage input proxy. */
public final class DevicePageTest {
    private static AccessibilityNodeInfo find(AccessibilityNodeInfo node, String label) {
        if (node == null) return null;
        if (String.valueOf(node.getText()).contains(label)
                || String.valueOf(node.getContentDescription()).contains(label)) return node;
        for (int i = 0; i < node.getChildCount(); i++) {
            AccessibilityNodeInfo child = find(node.getChild(i), label);
            if (child != null) return child;
        }
        return null;
    }

    private static Rect await(UiAutomation automation, String label) {
        long end = SystemClock.uptimeMillis() + 15000;
        while (SystemClock.uptimeMillis() < end) {
            automation.clearCache();
            AccessibilityNodeInfo item = find(automation.getRootInActiveWindow(), label);
            if (item != null) {
                Rect bounds = new Rect();
                item.getBoundsInScreen(bounds);
                if (!bounds.isEmpty()) return bounds;
            }
            SystemClock.sleep(150);
        }
        throw new AssertionError("Missing accessibility label: " + label);
    }

    private static void tap(UiAutomation automation, String label) {
        Rect bounds = await(automation, label);
        long start = SystemClock.uptimeMillis();
        for (int action : new int[]{ MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP }) {
            MotionEvent event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action,
                    bounds.exactCenterX(), bounds.exactCenterY(), 0);
            event.setSource(InputDevice.SOURCE_TOUCHSCREEN);
            try {
                assertTrue(automation.injectInputEvent(event, true));
            } finally {
                event.recycle();
            }
        }
        SystemClock.sleep(400);
    }

    @Test public void filterClearResetAndComposeChinese() {
        UiAutomation automation = InstrumentationRegistry.getInstrumentation().getUiAutomation();
        try (ActivityScenario<PilotActivity> screen = ActivityScenario.launch(PilotActivity.class)) {
            tap(automation, "已配对");
            tap(automation, "更多设备操作");
            tap(automation, "清空失效");
            tap(automation, "确认清空");
            tap(automation, "全部");
            await(automation, "荣耀手机");
            assertNull(find(automation.getRootInActiveWindow(), "小米手机"));
            tap(automation, "重置");
            tap(automation, "曾见");
            await(automation, "小米手机");
            tap(automation, "搜索名称");
            SystemClock.sleep(800);
            screen.onActivity(activity -> {
                View proxy = activity.getCurrentFocus();
                assertNotNull(proxy);
                InputConnection input = proxy.onCreateInputConnection(new EditorInfo());
                assertNotNull(input);
                assertTrue(input.setComposingText("gong", 1));
                assertTrue(input.commitText("工作", 1));
            });
            await(automation, "工作站");
            assertNull(find(automation.getRootInActiveWindow(), "小米手机"));
        }
    }
}
