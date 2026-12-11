pluginManagement {
    repositories {
        google()
        // Maven Central 偶发 429；Google 的官方镜像与 Central 内容一致，放在 Central 前优先解析。
        maven("https://maven-central.storage-download.googleapis.com/maven2/") {
            name = "MavenCentralMirror"
        }
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        maven("https://maven-central.storage-download.googleapis.com/maven2/") {
            name = "MavenCentralMirror"
        }
        mavenCentral()
    }
}
rootProject.name = "Sujian"
include(":app")
include(":core:designsystem")
include(":core:platform")
