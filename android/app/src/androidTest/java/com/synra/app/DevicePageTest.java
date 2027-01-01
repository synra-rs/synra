package com.synra.app;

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
        String text = String.valueOf(node.getText());
        String description = String.valueOf(node.getContentDescription());
        if (label.startsWith("=")) {
            String name = label.substring(1);
            if (description.equals(name) || text.equals(name)) return node;
        } else if (text.contains(label) || description.contains(label)) return node;
        for (int i = 0; i < node.getChildCount(); i++) {
            AccessibilityNodeInfo child = find(node.getChild(i), label);
            if (child != null) return child;
        }
        return null;
    }

    static Rect await(UiAutomation automation, String label) {
        long end = SystemClock.uptimeMillis() + 15000;
        while (SystemClock.uptimeMillis() < end) {
            if (android.os.Build.VERSION.SDK_INT >= 33) automation.clearCache();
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

    static void tap(UiAutomation automation, String label) {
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

    @Test public void scanCancelRecreateAndComposeChinese() {
        UiAutomation automation = InstrumentationRegistry.getInstrumentation().getUiAutomation();
        try (ActivityScenario<MainActivity> screen = ActivityScenario.launch(MainActivity.class)) {
            tap(automation, "=插件");
            await(automation, "本地安装");
            tap(automation, "=设置");
            await(automation, "已折叠");
            assertNull(find(automation.getRootInActiveWindow(), "=发布者密钥"));
            AccessibilityNodeInfo advanced = find(automation.getRootInActiveWindow(), "高级设置");
            assertNotNull(advanced);
            assertTrue(advanced.performAction(AccessibilityNodeInfo.ACTION_CLICK));
            await(automation, "已展开");
            await(automation, "发布者密钥");
            tap(automation, "=首页");
            await(automation, "管理设备");
            tap(automation, "=设备");
            tap(automation, "扫描设备");
            tap(automation, "取消扫描");
            await(automation, "扫描设备");
            tap(automation, "已配对");
            screen.recreate();
            await(automation, "更多设备操作");
            tap(automation, "全部");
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
            await(automation, "工作");
        }
    }

    @Test public void mouseHoverAndSystemBackStayOnDevices() {
        var runner = InstrumentationRegistry.getInstrumentation();
        UiAutomation ui = runner.getUiAutomation();
        try (ActivityScenario<MainActivity> screen = ActivityScenario.launch(MainActivity.class)) {
            tap(ui, "=设备");
            Rect trigger = await(ui, "更多设备操作");
            screen.onActivity(activity -> {
                View surface = surfaceOf(activity.findViewById(android.R.id.content));
                assertNotNull(surface);
                int[] offset = new int[2];
                surface.getLocationOnScreen(offset);
                long time = SystemClock.uptimeMillis();
                for (int action : new int[]{ MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE }) {
                    MotionEvent event = MotionEvent.obtain(time, time, action,
                            trigger.exactCenterX() - offset[0], trigger.exactCenterY() - offset[1], 0);
                    event.setSource(InputDevice.SOURCE_MOUSE);
                    try {
                        assertTrue(surface.dispatchGenericMotionEvent(event));
                    } finally {
                        event.recycle();
                    }
                }
            });
            await(ui, "=清空失效");
            runner.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK);
            SystemClock.sleep(500);
            await(ui, "扫描设备");
            assertNull(find(ui.getRootInActiveWindow(), "=清空失效"));
            runner.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK);
            await(ui, "管理设备");
        }
    }

    private static View surfaceOf(View view) {
        if (view instanceof android.view.SurfaceView) return view;
        if (view instanceof android.view.ViewGroup group) {
            for (int i = 0; i < group.getChildCount(); i++) {
                View child = surfaceOf(group.getChildAt(i));
                if (child != null) return child;
            }
        }
        return null;
    }
}
