# ML Kit, behind "Scan the code on the PC", builds these by reflection from the
# names in the manifest. R8 keeps the names but drops the constructors, and the
# release app then closes the moment the camera is asked to scan.
-keep class * implements com.google.firebase.components.ComponentRegistrar {
    <init>();
}
