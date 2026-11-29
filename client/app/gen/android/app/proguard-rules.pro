# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile
# The app's own Kotlin is called from Rust by name, which the shrinker cannot see.
-keep class io.github.jwkunz.eyerobot.MediaPlugin { *; }
-keep class io.github.jwkunz.eyerobot.TargetArgs { *; }
-keep class io.github.jwkunz.eyerobot.ReplaceArgs { *; }
-keep class io.github.jwkunz.eyerobot.ShareArgs { *; }
-keep class io.github.jwkunz.eyerobot.ConvertArgs { *; }
-keep class io.github.jwkunz.eyerobot.ProgressArgs { *; }
-keep class io.github.jwkunz.eyerobot.EndArgs { *; }
