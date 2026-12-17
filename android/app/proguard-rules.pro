-keep class org.mseek.app.Core {
    public static boolean protectSocket(int);
    native <methods>;
}

-keep class org.mseek.app.Business {
    public byte[] exchange(java.lang.String, byte[], int);
    public java.lang.String credential(java.lang.String, java.lang.String, java.lang.String);
    native <methods>;
}

-keep class com.longbridge.nsh.** { *; }

-keepclassmembers class * extends com.google.protobuf.GeneratedMessageLite {
    <fields>;
}
