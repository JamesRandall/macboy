// swift-tools-version: 6.2
import PackageDescription

// The core is Rust: scripts/build-core.sh makes build/lib/libboy.a first
// (scripts/build-app.sh does everything).
let package = Package(
    name: "MacBoy",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "macboy-mcp", targets: ["macboy-mcp"]),
        .executable(name: "MacBoy", targets: ["MacBoy"]),
    ],
    dependencies: [
        .package(url: "https://github.com/sparkle-project/Sparkle", from: "2.6.0"),
    ],
    targets: [
        .systemLibrary(name: "CBoy", path: "ffi/include"),
        .target(name: "BoyKit", dependencies: ["CBoy"], path: "Apps/BoyKit",
                linkerSettings: [.unsafeFlags(["-L\(Context.packageDirectory)/build/lib"])]),
        .target(name: "BoyAgent", dependencies: ["BoyKit"], path: "Tools/BoyAgent"),
        .executableTarget(name: "macboy-mcp", dependencies: ["BoyAgent"], path: "Tools/macboy-mcp"),
        .executableTarget(
            name: "MacBoy",
            dependencies: ["BoyKit", "BoyAgent", .product(name: "Sparkle", package: "Sparkle")],
            path: "Apps/MacBoy",
            exclude: ["Info.plist", "Resources"],
            // Sparkle.framework is embedded in Contents/Frameworks.
            linkerSettings: [.unsafeFlags(["-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks"])]
        ),
        .testTarget(name: "BoyAgentTests", dependencies: ["BoyAgent"], path: "Tests/BoyAgentTests"),
    ],
    swiftLanguageModes: [.v5]
)
