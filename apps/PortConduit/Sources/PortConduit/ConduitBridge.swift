import Foundation

struct RuntimeStatus: Codable {
    let stateRoot: String
    let runtimeRoot: String
    let wineInstalled: Bool
    let wineBin: String?
    let gsInstalled: Bool
    let gsBin: String?
    let brewAvailable: Bool
    let gsPkgURL: String?

    enum CodingKeys: String, CodingKey {
        case stateRoot = "state_root"
        case runtimeRoot = "runtime_root"
        case wineInstalled = "wine_installed"
        case wineBin = "wine_bin"
        case gsInstalled = "gs_installed"
        case gsBin = "gs_bin"
        case brewAvailable = "brew_available"
        case gsPkgURL = "gs_pkg_url"
    }
}

struct ModuleItem: Codable, Identifiable {
    let id: String
    let name: String
    let description: String
    let installed: Bool
    let prefix: String
    let executable: String
    let installerFilename: String?
    let capabilities: String
    let hasBridge: Bool
    let recommendedPrinter: String?
    let patchCount: Int

    enum CodingKeys: String, CodingKey {
        case id, name, description, installed, prefix, executable, capabilities
        case installerFilename = "installer_filename"
        case hasBridge = "has_bridge"
        case recommendedPrinter = "recommended_printer"
        case patchCount = "patch_count"
    }
}

struct ContainerItem: Codable, Identifiable {
    var id: String { name }
    let name: String
    let path: String
    let driveC: String
    let initialized: Bool
    let printers: [String]

    enum CodingKeys: String, CodingKey {
        case name, path, initialized, printers
        case driveC = "drive_c"
    }
}

struct PrinterListResult: Codable {
    let prefix: String
    let cupsPrinters: [String]
    let winePrinters: [String]

    enum CodingKeys: String, CodingKey {
        case prefix
        case cupsPrinters = "cups_printers"
        case winePrinters = "wine_printers"
    }
}

struct CommandOutput {
    let exitCode: Int32
    let stdout: String
    let stderr: String
}

enum ConduitCLI {
    /// Finds the `portconduit` Rust CLI binary in bundle Helpers, repo local/bin, target/release, or PATH.
    static func resolveBinary() -> URL? {
        let fm = FileManager.default

        if let envBin = ProcessInfo.processInfo.environment["PORTCONDUIT_CLI_BIN"],
           fm.isExecutableFile(atPath: envBin)
        {
            return URL(fileURLWithPath: envBin)
        }

        // Bundled inside PortConduit.app/Contents/Helpers/portconduit
        let bundleHelper = Bundle.main.bundleURL
            .appendingPathComponent("Contents/Helpers/portconduit")
        if fm.isExecutableFile(atPath: bundleHelper.path) {
            return bundleHelper
        }

        // Walk upward from current directory and executable path to locate a repo checkout
        var searchRoots: [URL] = [URL(fileURLWithPath: fm.currentDirectoryPath)]
        if let exeURL = Bundle.main.executableURL {
            searchRoots.append(exeURL.deletingLastPathComponent())
        }

        for start in searchRoots {
            var dir = start
            for _ in 0..<8 {
                let localBin = dir.appendingPathComponent("local/bin/portconduit")
                if fm.isExecutableFile(atPath: localBin.path) {
                    return localBin
                }
                let releaseBin = dir.appendingPathComponent("target/release/portconduit")
                if fm.isExecutableFile(atPath: releaseBin.path) {
                    return releaseBin
                }
                let debugBin = dir.appendingPathComponent("target/debug/portconduit")
                if fm.isExecutableFile(atPath: debugBin.path) {
                    return debugBin
                }
                let parent = dir.deletingLastPathComponent()
                if parent.path == dir.path { break }
                dir = parent
            }
        }

        let userLocal = fm.homeDirectoryForCurrentUser.appendingPathComponent(".local/bin/portconduit")
        if fm.isExecutableFile(atPath: userLocal.path) {
            return userLocal
        }
        return nil
    }

    static func resolveExtensionDir() -> URL? {
        let fm = FileManager.default
        let bundled = Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/extension")
        if fm.fileExists(atPath: bundled.path) {
            return bundled
        }
        var dir = URL(fileURLWithPath: fm.currentDirectoryPath)
        for _ in 0..<8 {
            let ext = dir.appendingPathComponent("extension")
            if fm.fileExists(atPath: ext.appendingPathComponent("manifest.json").path) {
                return ext
            }
            let parent = dir.deletingLastPathComponent()
            if parent.path == dir.path { break }
            dir = parent
        }
        return nil
    }

    static func run(
        arguments: [String],
        onLine: (@Sendable (String) -> Void)? = nil
    ) async -> CommandOutput {
        guard let bin = resolveBinary() else {
            return CommandOutput(
                exitCode: 127,
                stdout: "",
                stderr: "Could not find `portconduit` CLI binary. Build it first with `cargo build --release`."
            )
        }

        return await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                let process = Process()
                process.executableURL = bin
                process.arguments = arguments

                let outPipe = Pipe()
                let errPipe = Pipe()
                process.standardOutput = outPipe
                process.standardError = errPipe

                var outData = Data()
                var errData = Data()
                let lock = NSLock()

                outPipe.fileHandleForReading.readabilityHandler = { handle in
                    let chunk = handle.availableData
                    if chunk.isEmpty { return }
                    lock.lock()
                    outData.append(chunk)
                    lock.unlock()
                    if let text = String(data: chunk, encoding: .utf8), !text.isEmpty {
                        onLine?(text)
                    }
                }
                errPipe.fileHandleForReading.readabilityHandler = { handle in
                    let chunk = handle.availableData
                    if chunk.isEmpty { return }
                    lock.lock()
                    errData.append(chunk)
                    lock.unlock()
                    if let text = String(data: chunk, encoding: .utf8), !text.isEmpty {
                        onLine?(text)
                    }
                }

                do {
                    try process.run()
                    process.waitUntilExit()
                } catch {
                    outPipe.fileHandleForReading.readabilityHandler = nil
                    errPipe.fileHandleForReading.readabilityHandler = nil
                    continuation.resume(
                        returning: CommandOutput(
                            exitCode: 1,
                            stdout: "",
                            stderr: "Failed to start portconduit: \(error.localizedDescription)"
                        )
                    )
                    return
                }

                outPipe.fileHandleForReading.readabilityHandler = nil
                errPipe.fileHandleForReading.readabilityHandler = nil
                let remOut = outPipe.fileHandleForReading.readDataToEndOfFile()
                let remErr = errPipe.fileHandleForReading.readDataToEndOfFile()
                lock.lock()
                outData.append(remOut)
                errData.append(remErr)
                lock.unlock()

                continuation.resume(
                    returning: CommandOutput(
                        exitCode: process.terminationStatus,
                        stdout: String(data: outData, encoding: .utf8) ?? "",
                        stderr: String(data: errData, encoding: .utf8) ?? ""
                    )
                )
            }
        }
    }
}
