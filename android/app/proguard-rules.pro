# Generated UniFFI signatures and JNA structure field names are part of the ABI.
-keep class com.synra.app.bindings.** { *; }
-keep class com.sun.jna.** { *; }
-keep class * extends com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }

# JNA's desktop-only Native.AWT helpers reference these absent Android classes.
# The mobile bindings use JNA structures, callbacks and direct library calls only.
-dontwarn java.awt.Component
-dontwarn java.awt.GraphicsEnvironment
-dontwarn java.awt.HeadlessException
-dontwarn java.awt.Window
# GPUI calls its managed input, accessibility and document helpers by exact JNI name.
-keep class dev.gpui.mobile.** { *; }
-keep class com.synra.app.MainActivity { *; }
