package com.synra.app;

import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import android.app.UiAutomation;
import android.os.Debug;
import android.os.SystemClock;
import android.util.Log;
import androidx.lifecycle.Lifecycle;
import androidx.test.core.app.ActivityScenario;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.File;
import org.junit.Test;

/** Run one process per sample. The shell driver selects the Chinese locale. */
public final class WorkspaceProbe {
    @Test public void deviceReadyAndResume() {
        String count = InstrumentationRegistry.getArguments().getString("workspaceResumes");
        if (count == null) return;
        int cycles = Integer.parseInt(count);
        UiAutomation automation = InstrumentationRegistry.getInstrumentation().getUiAutomation();
        long start = SystemClock.elapsedRealtime();
        try (ActivityScenario<MainActivity> screen = ActivityScenario.launch(MainActivity.class)) {
            DevicePageTest.tap(automation, "=设备");
            DevicePageTest.await(automation, "扫描设备");
            sample("ready", start);
            for (int n = 0; n < cycles; n++) {
                screen.moveToState(Lifecycle.State.CREATED);
                long resume = SystemClock.elapsedRealtime();
                screen.moveToState(Lifecycle.State.RESUMED);
                DevicePageTest.await(automation, "扫描设备");
                sample("resume", resume);
            }
            if (cycles > 0) {
                long cpu = android.os.Process.getElapsedCpuTime();
                long idle = SystemClock.elapsedRealtime();
                SystemClock.sleep(5000);
                Log.i("SynraBudget", "idleMs=" + (SystemClock.elapsedRealtime() - idle)
                        + " cpuMs=" + (android.os.Process.getElapsedCpuTime() - cpu));
            }
        }
    }

    private static void sample(String phase, long start) {
        long elapsed = SystemClock.elapsedRealtime() - start;
        String[] threads = new File("/proc/self/task").list();
        assertNotNull(threads);
        assertTrue(threads.length > 0);
        Log.i("SynraBudget", phase + " ms=" + elapsed + " pssKiB=" + Debug.getPss()
                + " threads=" + threads.length);
    }
}
