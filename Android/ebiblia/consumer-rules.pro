# The native library (libebiblia.so) finds these by name: classes, methods and constructors. Keep them as they are.
-keep class org.logoshub.ebiblia.EbNative { *; }
-keep class org.logoshub.ebiblia.EbException { <init>(int, byte[]); *; }
-keep class org.logoshub.ebiblia.EbFetchCall { *; }
-keep interface org.logoshub.ebiblia.EbFetcher { *; }
-keep interface org.logoshub.ebiblia.EbProgress { *; }
-keepclassmembers class * implements org.logoshub.ebiblia.EbFetcher { public *; }
-keepclassmembers class * implements org.logoshub.ebiblia.EbProgress { public *; }
