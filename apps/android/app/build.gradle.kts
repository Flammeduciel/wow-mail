plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "work.flamme.wouahmail"
    compileSdk = 36

    defaultConfig {
        applicationId = "work.flamme.wouahmail"
        minSdk = 26
        targetSdk = 36
        versionCode = 9
        versionName = "2.0.8"
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Test builds are signed with the debug key (never published as is).
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures { compose = true }
    packaging {
        resources {
            // mailcap and javamail.* stay: JavaMail reads them for providers and MIME handlers.
            excludes += setOf("META-INF/LICENSE*", "META-INF/NOTICE*", "META-INF/*.kotlin_module")
        }
    }
    testOptions { unitTests.isReturnDefaultValues = true }
    // Screenshot tests live apart so that normal builds never need Paparazzi.
    if (project.hasProperty("screens")) sourceSets.getByName("test").java.srcDir("src/screens/java")
}

if (project.hasProperty("screens")) apply(plugin = "app.cash.paparazzi")

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2025.06.00")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.1")
    implementation("androidx.core:core-ktx:1.16.0")
    implementation("androidx.biometric:biometric:1.1.0")
    // biometric 1.1.0 pulls fragment 1.2.5, whose FragmentActivity rejects the
    // request codes of the Activity Result API (crash on every permission request).
    implementation("androidx.fragment:fragment-ktx:1.8.9")
    implementation("androidx.security:security-crypto:1.0.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    implementation("com.sun.mail:android-mail:1.6.7")
    implementation("com.sun.mail:android-activation:1.6.7")
    // BIMI brand logos are SVG Tiny PS.
    implementation("com.caverock:androidsvg-aar:1.4")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")
    testImplementation("org.xerial:sqlite-jdbc:3.50.3.0")
    // Real IMAP server for the sync tests (JavaMail itself comes from android-mail).
    testImplementation("com.icegreen:greenmail:1.6.15") { exclude(group = "com.sun.mail"); exclude(group = "javax.activation") }
    debugImplementation("androidx.compose.ui:ui-tooling")
    implementation("androidx.compose.ui:ui-tooling-preview")
}
