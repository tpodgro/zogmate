pluginManagement {
    repositories {
        google()
        // Le miroir de Google d'abord : Maven Central limite parfois les robots de GitHub.
        maven("https://maven-central.storage-download.googleapis.com/maven2")
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        // Le miroir de Google d'abord : Maven Central limite parfois les robots de GitHub.
        maven("https://maven-central.storage-download.googleapis.com/maven2")
        mavenCentral()
    }
}
rootProject.name = "Zogmate"
include(":app")
