package com.synra.app.test;

import android.app.Activity;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Intent;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;

import java.io.FileNotFoundException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.concurrent.atomic.AtomicInteger;

/** Framework-only sender in the test APK. Never forwards caller-selected files or targets. */
public final class PackageSource extends ContentProvider {
    private static final String TYPE = "application/x-synra";
    private final AtomicInteger reads = new AtomicInteger();

    public static final class Share extends Activity {
        @Override protected void onCreate(Bundle state) {
            super.onCreate(state);
            String source = getPackageName();
            String target = source.substring(0, source.length() - ".test".length());
            String prefix = "content://" + source + ".samples/";
            Uri good = Uri.parse(prefix + "hotkey.synra");
            Uri bad = Uri.parse(prefix + "invalid.synra");
            String kind = getIntent().getStringExtra("kind");
            Intent offer;
            if ("multiple".equals(kind)) {
                ArrayList<Uri> files = new ArrayList<>();
                files.add(bad);
                files.add(good);
                offer = new Intent(Intent.ACTION_SEND_MULTIPLE).setType(TYPE)
                        .putParcelableArrayListExtra(Intent.EXTRA_STREAM, files);
            } else if ("single".equals(kind)) {
                offer = new Intent(Intent.ACTION_SEND).setType(TYPE)
                        .putExtra(Intent.EXTRA_STREAM, good);
            } else if ("slow".equals(kind)) {
                offer = new Intent(Intent.ACTION_VIEW).setData(Uri.parse(prefix + "slow.synra"));
            } else {
                offer = new Intent(Intent.ACTION_VIEW).setDataAndType(bad, TYPE);
            }
            offer.setPackage(target).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivity(offer);
            finish();
        }
    }

    @Override public boolean onCreate() { return true; }
    @Override public String getType(Uri uri) { return TYPE; }

    @Override public Cursor query(Uri uri, String[] fields, String where, String[] args, String order) {
        MatrixCursor cursor = new MatrixCursor(new String[]{"opens", android.provider.OpenableColumns.DISPLAY_NAME});
        cursor.addRow(new Object[]{reads.get(), uri.getLastPathSegment()});
        return cursor;
    }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        boolean good = "/hotkey.synra".equals(uri.getPath());
        boolean slow = "/slow.synra".equals(uri.getPath());
        if (!"r".equals(mode) || !(good || slow || "/invalid.synra".equals(uri.getPath()))) {
            throw new FileNotFoundException();
        }
        try {
            ParcelFileDescriptor[] pipe = ParcelFileDescriptor.createPipe();
            reads.incrementAndGet();
            new Thread(() -> {
                try (OutputStream out = new ParcelFileDescriptor.AutoCloseOutputStream(pipe[1])) {
                    if (slow) {
                        for (int count = 0; count < 150; count++) {
                            out.write(1);
                            android.os.SystemClock.sleep(100);
                        }
                        return;
                    }
                    if (!good) {
                        out.write(new byte[]{1, 2, 3});
                        return;
                    }
                    try (InputStream in = getContext().getAssets().open("hotkey.synra")) {
                        byte[] data = new byte[8192];
                        int n;
                        while ((n = in.read(data)) > 0) out.write(data, 0, n);
                    }
                } catch (IOException ignored) {
                    // Closing the receiver also closes the pipe.
                }
            }, "fixture-pipe").start();
            return pipe[0];
        } catch (IOException error) {
            throw new FileNotFoundException("No pipe available");
        }
    }

    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues values, String where, String[] args) {
        throw new UnsupportedOperationException();
    }
    @Override public int delete(Uri uri, String where, String[] args) { throw new UnsupportedOperationException(); }
}
