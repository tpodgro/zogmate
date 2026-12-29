# Appelés depuis Rust, par leur nom.
-keep class com.zogmate.core.Native { *; }
-keep interface com.zogmate.core.Listener { *; }
-keepclassmembers class * implements com.zogmate.core.Listener {
    void onEvent(java.lang.String);
    int openAudio(boolean, long);
    void closeAudio(boolean, long);
}
