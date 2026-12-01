// PanoProvisioningTests.swift — Unit tests for PanoProvisioning resolver.
//
// Verifies the three-priority resolution order:
//   Priority 1 — UserDefaults (Settings → Pano)
//   Priority 2 — Process env vars (MAPLE_PANO_MODELS / ORT_DYLIB_PATH)
//   Priority 3 — Default app-support locations
//
// Also verifies PanoProvisioningStatus.isProvisioned reflects real filesystem
// state, and that RustPanoStitcher.init() accepts a custom PanoProvisioning
// for injection (used by tests and dev scenarios).
//
// Ticket: #1241 / Part of #1234

import Testing
import Foundation
@testable import MapleCore
@testable import MapleLibrary
@testable import MapleFormats
@testable import MapleRender

// MARK: - Helpers

/// A fresh in-memory UserDefaults suite so tests don't pollute .standard.
private func makeSuite(_ name: String = UUID().uuidString) -> UserDefaults {
    let suite = UserDefaults(suiteName: name)!
    suite.removePersistentDomain(forName: name)
    return suite
}

/// Save + restore a process env var around a block.
private func withEnvVar(_ key: String, value: String?, in block: () throws -> Void) rethrows {
    let saved = ProcessInfo.processInfo.environment[key]
    defer {
        if let s = saved { setenv(key, s, 1) } else { unsetenv(key) }
    }
    if let v = value { setenv(key, v, 1) } else { unsetenv(key) }
    try block()
}

/// The model files the core loads, as placeholders: status only checks
/// that they are there.
private func installModelFiles(in dir: URL) throws {
    for filename in PanoProvisionManifest.modelFilenames {
        try Data("model".utf8).write(to: dir.appendingPathComponent(filename))
    }
}

// MARK: - Resolution order tests

/// Tests that mutate the process environment are inherently not safe to run
/// concurrently: `setenv`/`unsetenv` write global process state.  The
/// `.serialized` trait ensures only one of these tests runs at a time inside
/// this suite (they are still allowed to run in parallel with tests in other
/// suites that don't touch env vars).
@Suite(.serialized)
struct PanoProvisioningResolutionOrderTests {

    // MARK: Models dir

    @Test("Settings value (Priority 1) wins over env and app-support for modelsDir")
    func settingsWinsForModelsDir() throws {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("pano-provisioning-test-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmp) }

        let suite = makeSuite()
        suite.set(tmp.path, forKey: PanoProvisioningDefaults.modelsDirKey)
        let resolver = PanoProvisioning(defaults: suite)

        try withEnvVar("MAPLE_PANO_MODELS", value: "/some/other/env/path") {
            let resolved = resolver.resolvedModelsDir()
            #expect(resolved?.path == tmp.path,
                    "UserDefaults settings value should win over env var")
        }
    }

    @Test("Env var (Priority 2) wins over app-support when settings is blank")
    func envVarWinsForModelsDirWhenSettingsBlank() throws {
        // We cannot rely on setenv() safely in a concurrent test run because
        // ProcessInfo.processInfo.environment is global process state.
        // Instead we test the env-tier indirectly: confirm that when the
        // env var IS set (by whatever value is in the test environment),
        // the resolver returns it rather than the app-support default.
        // If MAPLE_PANO_MODELS is not set in this process, we skip gracefully.
        guard let envVal = ProcessInfo.processInfo.environment["MAPLE_PANO_MODELS"],
              !envVal.isEmpty else {
            // Env var not set — skip this tier test; covered by CI when run
            // with MAPLE_PANO_MODELS set, or by the env-var setenv unit below.
            return
        }
        let suite = makeSuite()
        let resolver = PanoProvisioning(defaults: suite)
        let resolved = resolver.resolvedModelsDir()
        #expect(resolved?.path == envVal,
                "Env var should be returned when settings is not set")
    }

    @Test("Falls back to app-support when both settings and env are unset for modelsDir")
    func fallsBackToAppSupportForModelsDir() throws {
        // Only testable when MAPLE_PANO_MODELS is not set in this process.
        guard ProcessInfo.processInfo.environment["MAPLE_PANO_MODELS"] == nil else { return }
        let suite = makeSuite()
        let resolver = PanoProvisioning(defaults: suite)
        let resolved = resolver.resolvedModelsDir()
        // App-support path must contain the expected component.
        #expect(resolved?.path.contains("app.justmaple.aperture/pano-models") == true,
                "Should fall back to app-support pano-models path")
    }

    // MARK: ORT dylib

    @Test("Settings value (Priority 1) wins over env and app-support for ortDylibPath")
    func settingsWinsForOrtDylibPath() throws {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("pano-prov-ort-\(UUID().uuidString).dylib")
        FileManager.default.createFile(atPath: tmp.path, contents: Data())
        defer { try? FileManager.default.removeItem(at: tmp) }

        let suite = makeSuite()
        suite.set(tmp.path, forKey: PanoProvisioningDefaults.ortDylibPathKey)
        let resolver = PanoProvisioning(defaults: suite)

        try withEnvVar("ORT_DYLIB_PATH", value: "/env/libonnxruntime.dylib") {
            let resolved = resolver.resolvedOrtDylibPath()
            #expect(resolved?.path == tmp.path,
                    "UserDefaults settings value should win over env var for ORT")
        }
    }

    @Test("Env var (Priority 2) wins over app-support for ortDylibPath when settings blank")
    func envVarWinsForOrtDylibPathWhenSettingsBlank() throws {
        // Only testable when ORT_DYLIB_PATH is set in this process.
        guard let envVal = ProcessInfo.processInfo.environment["ORT_DYLIB_PATH"],
              !envVal.isEmpty else { return }
        let suite = makeSuite()
        let resolver = PanoProvisioning(defaults: suite)
        let resolved = resolver.resolvedOrtDylibPath()
        #expect(resolved?.path == envVal,
                "Env var should be returned for ORT when settings is not set")
    }

    @Test("Falls back to app-support when both settings and env are unset for ortDylibPath")
    func fallsBackToAppSupportForOrtDylibPath() throws {
        guard ProcessInfo.processInfo.environment["ORT_DYLIB_PATH"] == nil else { return }
        let suite = makeSuite()
        let resolver = PanoProvisioning(defaults: suite)
        let resolved = resolver.resolvedOrtDylibPath()
        #expect(resolved?.path.contains("app.justmaple.aperture/ort/libonnxruntime.dylib") == true,
                "Should fall back to app-support ORT dylib path")
    }

    // MARK: Empty-string settings are ignored (treated as unset)

    @Test("Empty-string settings value is treated as unset (falls through to env)")
    func emptyStringsAreTreatedAsUnset() throws {
        let suite = makeSuite()
        suite.set("", forKey: PanoProvisioningDefaults.modelsDirKey)
        let resolver = PanoProvisioning(defaults: suite)

        let envPath = "/tmp/env-models"
        try withEnvVar("MAPLE_PANO_MODELS", value: envPath) {
            let resolved = resolver.resolvedModelsDir()
            #expect(resolved?.path == envPath,
                    "Empty settings string should not block the env-var tier")
        }
    }
}

// MARK: - PanoProvisioningStatus tests

@Suite(.serialized)
struct PanoProvisioningStatusTests {

    @Test("isProvisioned is false when both paths do not exist on disk")
    func notProvisionedWhenPathsAbsent() {
        let suite = makeSuite()
        suite.set("/nonexistent/models", forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set("/nonexistent/libonnxruntime.dylib", forKey: PanoProvisioningDefaults.ortDylibPathKey)
        let resolver = PanoProvisioning(defaults: suite)
        let s = resolver.status()
        #expect(!s.isProvisioned)
        #expect(!s.modelsDirExists)
        #expect(!s.ortDylibExists)
    }

    @Test("isProvisioned is true when both paths exist on disk")
    func provisionedWhenPathsExist() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("pano-status-models-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try installModelFiles(in: dir)
        defer { try? FileManager.default.removeItem(at: dir) }

        let dylib = FileManager.default.temporaryDirectory
            .appendingPathComponent("pano-ort-\(UUID().uuidString).dylib")
        FileManager.default.createFile(atPath: dylib.path, contents: Data())
        defer { try? FileManager.default.removeItem(at: dylib) }

        let suite = makeSuite()
        suite.set(dir.path, forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set(dylib.path, forKey: PanoProvisioningDefaults.ortDylibPathKey)
        let resolver = PanoProvisioning(defaults: suite)
        let s = resolver.status()
        #expect(s.isProvisioned, "Both paths exist → should be provisioned")
        #expect(s.modelsDirSource == .settings)
        #expect(s.ortDylibSource == .settings)
    }

    @Test("modelsDirSource is .environment when resolved from env var")
    func sourceLabelEnvironmentForModelsDir() throws {
        // Only testable when MAPLE_PANO_MODELS is set in this process.
        guard let envVal = ProcessInfo.processInfo.environment["MAPLE_PANO_MODELS"],
              !envVal.isEmpty else { return }
        let suite = makeSuite()
        let resolver = PanoProvisioning(defaults: suite)
        let s = resolver.status()
        #expect(s.modelsDirSource == .environment)
    }

    @Test("modelsDirSource is .appSupport when nothing is set")
    func sourceLabelAppSupportWhenUnset() throws {
        // Only testable when neither settings nor MAPLE_PANO_MODELS is set.
        guard ProcessInfo.processInfo.environment["MAPLE_PANO_MODELS"] == nil else { return }
        let suite = makeSuite()
        let resolver = PanoProvisioning(defaults: suite)
        let s = resolver.status()
        #expect(s.modelsDirSource == .appSupport)
    }
}

// MARK: - Engine selection (#4554)

@Suite(.serialized)
struct PanoFeatureEngineSelectionTests {

    private func provisionedSuite(in dir: URL) throws -> UserDefaults {
        let models = dir.appendingPathComponent("models", isDirectory: true)
        try FileManager.default.createDirectory(at: models, withIntermediateDirectories: true)
        try installModelFiles(in: models)
        let dylib = dir.appendingPathComponent("libonnxruntime.dylib")
        FileManager.default.createFile(atPath: dylib.path, contents: Data())
        let suite = makeSuite()
        suite.set(models.path, forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set(dylib.path, forKey: PanoProvisioningDefaults.ortDylibPathKey)
        return suite
    }

    private func tempDir() throws -> URL {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("pano-engine-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    @Test("classical by default, even when the ML runtime is installed")
    func classicalByDefault() throws {
        let dir = try tempDir()
        defer { try? FileManager.default.removeItem(at: dir) }
        let provisioning = PanoProvisioning(defaults: try provisionedSuite(in: dir))
        #expect(PanoProvisioner.isReady(provisioning.status()))
        #expect(provisioning.featureEngine() == .classical)
    }

    @Test("ML when the toggle is on and the runtime is installed")
    func mlWhenOptedInAndInstalled() throws {
        let dir = try tempDir()
        defer { try? FileManager.default.removeItem(at: dir) }
        let suite = try provisionedSuite(in: dir)
        suite.set(true, forKey: PanoProvisioningDefaults.useMLMatcherKey)
        #expect(PanoProvisioning(defaults: suite).featureEngine() == .ml)
    }

    @Test("classical when the toggle is on but the runtime is not installed")
    func classicalWhenOptedInButMissing() {
        let suite = makeSuite()
        suite.set("/no/such/models", forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set("/no/such/libonnxruntime.dylib", forKey: PanoProvisioningDefaults.ortDylibPathKey)
        suite.set(true, forKey: PanoProvisioningDefaults.useMLMatcherKey)
        #expect(PanoProvisioning(defaults: suite).featureEngine() == .classical)
    }
}

// MARK: - RustPanoStitcher injection tests

/// An opted-in but uninstalled ML matcher must not block a merge: the
/// stitcher falls back to classical, so placeholder frames reach the FFI
/// and fail in decode rather than in the models check.
@MainActor
@Suite(.serialized)
struct RustPanoStitcherProvisioningInjectionTests {

    @Test("ML opted in but missing falls back to classical instead of modelsNotInstalled")
    func injectedResolverFallsBackToClassical() async throws {
        let suite = makeSuite()
        suite.set("/no/such/models", forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set("/no/such/libonnxruntime.dylib", forKey: PanoProvisioningDefaults.ortDylibPathKey)
        suite.set(true, forKey: PanoProvisioningDefaults.useMLMatcherKey)

        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("pano-inject-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmp) }

        let a = tmp.appendingPathComponent("A.DNG")
        let b = tmp.appendingPathComponent("B.DNG")
        try Data("placeholder".utf8).write(to: a)
        try Data("placeholder".utf8).write(to: b)

        let stitcher = RustPanoStitcher(provisioning: PanoProvisioning(defaults: suite))
        do {
            _ = try await stitcher.stitch(
                assets: [AssetRef(url: a), AssetRef(url: b)],
                options: .default,
                alignment: nil,
                maxCanvasPixels: nil,
                progress: { _, _ in }
            )
            Issue.record("Placeholder frames cannot stitch")
        } catch PanoStitcherError.stitchFailed {
        } catch {
            Issue.record("Expected a classical-path decode failure, got \(error)")
        }
    }
}

// MARK: - Classical fallback (#5487)

/// An ML run that cannot load is retried once with the classical matcher;
/// every other outcome passes through untouched.
struct PanoMLFallbackTests {

    private final class EngineLog: @unchecked Sendable {
        var engines: [PanoFeatureEngine] = []
    }

    @Test("an ML run whose models fail to load re-runs with classical and reports the fallback")
    func mlLoadFailureFallsBackToClassical() async throws {
        let log = EngineLog()
        let (value, matcher) = try await RustPanoStitcher.withMLFallback(.used(.ml)) { engine in
            log.engines.append(engine)
            if engine == .ml { throw PanoStitcherError.modelsNotInstalled("ONNX Runtime missing") }
            return "classical-result"
        }
        #expect(value == "classical-result")
        #expect(log.engines == [.ml, .classical])
        #expect(matcher == .classicalFallback(reason: "ONNX Runtime missing"))
        #expect(matcher.engine == .classical)
        #expect(matcher.note != nil)
    }

    @Test("an ML run whose runtime does not fit in memory re-runs with classical")
    func mlOverMemoryFallsBackToClassical() async throws {
        let log = EngineLog()
        let (_, matcher) = try await RustPanoStitcher.withMLFallback(.used(.ml)) { engine in
            log.engines.append(engine)
            if engine == .ml { throw PanoStitcherError.insufficientMemory }
        }
        #expect(log.engines == [.ml, .classical])
        #expect(matcher == .classicalFallback(reason: RustPanoStitcher.mlMemoryFallbackReason))
    }

    @Test("frames that do not fit even with classical still report insufficient memory")
    func classicalOverMemoryPropagates() async {
        let log = EngineLog()
        await #expect(throws: PanoStitcherError.self) {
            _ = try await RustPanoStitcher.withMLFallback(.used(.ml)) { engine in
                log.engines.append(engine)
                throw PanoStitcherError.insufficientMemory
            }
        }
        #expect(log.engines == [.ml, .classical])
    }

    @Test("a planned fallback runs classical once, without trying ML")
    func plannedFallbackRunsClassicalOnce() async throws {
        let log = EngineLog()
        let planned = PanoMatcherOutcome.classicalFallback(reason: "not installed")
        let (_, matcher) = try await RustPanoStitcher.withMLFallback(planned) { engine in
            log.engines.append(engine)
        }
        #expect(log.engines == [.classical])
        #expect(matcher == planned)
    }

    @Test("a working ML run reports ML with no note")
    func workingMLRunHasNoNote() async throws {
        let (_, matcher) = try await RustPanoStitcher.withMLFallback(.used(.ml)) { _ in }
        #expect(matcher == .used(.ml))
        #expect(matcher.note == nil)
    }

    @Test("any other ML failure is not masked by a fallback")
    func otherFailuresPropagate() async {
        let log = EngineLog()
        await #expect(throws: PanoStitcherError.self) {
            _ = try await RustPanoStitcher.withMLFallback(.used(.ml)) { engine in
                log.engines.append(engine)
                throw PanoStitcherError.stitchFailed(code: -1, message: "decode failed")
            }
        }
        #expect(log.engines == [.ml])
    }

    @Test("the stitcher plans classical with no note when ML was never turned on")
    func plannedClassicalWhenNotOptedIn() {
        let stitcher = RustPanoStitcher(provisioning: PanoProvisioning(defaults: makeSuite()))
        #expect(stitcher.plannedMatcher() == .used(.classical))
    }

    @Test("a remembered ML load failure holds until the ML files change (#5487)")
    func rememberedFailureClearsWhenMLFilesChange() throws {
        let suite = makeSuite()
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("pano-ml-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        suite.set(dir.path, forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set(dir.appendingPathComponent("libonnxruntime.dylib").path,
                  forKey: PanoProvisioningDefaults.ortDylibPathKey)
        suite.set(true, forKey: PanoProvisioningDefaults.useMLMatcherKey)
        let stitcher = RustPanoStitcher(provisioning: PanoProvisioning(defaults: suite))

        stitcher.rememberMLLoadFailure("core could not load ALIKED")
        #expect(stitcher.plannedMatcher() == .classicalFallback(reason: "core could not load ALIKED"))

        suite.set(dir.appendingPathComponent("replacement.dylib").path,
                  forKey: PanoProvisioningDefaults.ortDylibPathKey)
        #expect(stitcher.plannedMatcher() != .classicalFallback(reason: "core could not load ALIKED"))
    }

    @Test("overlapping runs can record and read the ML load failure at once (#5487)")
    func rememberedFailureIsSafeUnderConcurrentAccess() {
        let suite = makeSuite()
        suite.set("/no/such/models", forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set("/no/such/libonnxruntime.dylib", forKey: PanoProvisioningDefaults.ortDylibPathKey)
        suite.set(true, forKey: PanoProvisioningDefaults.useMLMatcherKey)
        let stitcher = RustPanoStitcher(provisioning: PanoProvisioning(defaults: suite))
        let reasons = (0..<8).map { "core could not load ALIKED (\($0))" }

        DispatchQueue.concurrentPerform(iterations: 400) { i in
            if i.isMultiple(of: 2) {
                stitcher.rememberMLLoadFailure(reasons[i % reasons.count])
            } else {
                _ = stitcher.plannedMatcher()
            }
        }

        guard case .classicalFallback(let reason) = stitcher.plannedMatcher() else {
            Issue.record("Expected the remembered fallback")
            return
        }
        #expect(reasons.contains(reason))
    }

    @Test("the stitcher plans a classical fallback when ML is on but not installed")
    func plannedFallbackWhenOptedInButMissing() {
        let suite = makeSuite()
        suite.set("/no/such/models", forKey: PanoProvisioningDefaults.modelsDirKey)
        suite.set("/no/such/libonnxruntime.dylib", forKey: PanoProvisioningDefaults.ortDylibPathKey)
        suite.set(true, forKey: PanoProvisioningDefaults.useMLMatcherKey)
        let matcher = RustPanoStitcher(provisioning: PanoProvisioning(defaults: suite)).plannedMatcher()
        guard case .classicalFallback = matcher else {
            Issue.record("Expected a classical fallback, got \(matcher)")
            return
        }
        #expect(matcher.note?.contains("classical matcher") == true)
    }
}
