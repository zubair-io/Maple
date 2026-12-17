// FilmStrengthCommitTests.swift — reported-bug repro for epic #2683.
//
// Bug: "applying the effect at 100% strength shuts the effect off."
// Reproduces the EXACT write path `EditorFilmLooks`'s strength `LivingSlider`
// binding drives — `EditorState.arm(subParamId:)` /
// `setArmedDisplayValue(_:)` / `commit()` — with no SwiftUI involved, so
// the failure (if real) is pinned at the model/logic seam per the
// systematic-debugging brief.

import XCTest
@testable import MapleCore
@testable import MapleRender

@MainActor
final class FilmStrengthCommitTests: EditorTestCase {

    private func makeState() -> EditorState {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString)
            .appendingPathExtension("dng")
        let session = EditSession(asset: AssetRef(url: url))
        return EditorState(session: session, armedGroup: .effects, armedTool: .filmLook)
    }

    /// Mirrors `EditorFilmLooks.strengthSlider`'s `Binding.set` closure exactly.
    private func dragStrength(_ state: EditorState, to value: Double) {
        let sub = Tool.filmLook.subParams[0]
        if state.armedSubParamId != sub.id {
            state.arm(subParamId: sub.id)
        }
        state.setArmedDisplayValue(value)
    }

    func testSimulationGrainUsesLiveSliderAndLeavesDecodeUnchanged() {
        let state = makeState()
        let baseline = RawCoreBridge.stripAppleGPUStages(state.session.model)
        XCTAssertEqual(FilmCatalog.simulations.count, 10)
        for (index, look) in FilmCatalog.simulations.enumerated() {
            XCTAssertEqual(FilmCatalog.simulationCode(look.id), UInt32(index + 1))
            XCTAssertEqual(FilmCatalog.simulationCode(FilmCatalog.featuredIDs[index]), 0)
        }
        state.session.model.filmLook = FilmCatalog.simulationIDs[0]
        let sub = Tool.filmLook.subParams[1]
        XCTAssertEqual(sub.defaultDisplayValue, 1.46)
        XCTAssertEqual(sub.range, 0...2.92)
        state.arm(subParamId: sub.id)
        state.setArmedDisplayValue(0)
        XCTAssertEqual(state.session.model.filmGrain, 0)
        XCTAssertEqual(state.session.model.filmStrength, 100)
        XCTAssertEqual(RawCoreBridge.stripAppleGPUStages(state.session.model), baseline)
    }

    func testSimulationGrainGesturesPersistAcrossReopening() async throws {
        let root = (0..<7).reduce(URL(fileURLWithPath: #filePath)) { url, _ in url.deletingLastPathComponent() }
        let source = root.appendingPathComponent("test-fixtures/batch-transfer/source.dng")
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let raw = folder.appendingPathComponent("film.dng")
        try FileManager.default.copyItem(at: source, to: raw)
        let sidecar = SidecarPath.sidecarURL(for: raw)
        let session = EditSession(asset: AssetRef(url: raw))
        await session.loadSidecar()
        let state = EditorState(session: session, armedGroup: .effects, armedTool: .filmLook)
        for id in FilmCatalog.simulationIDs {
            state.commit()
            session.model.filmLook = id
            session.model.filmStrength = 73
            for grain in [2.92, 0.0, 1.8, 1.46] {
                state.beginSliderInteraction(tool: .filmLook, subParamID: "filmGrain")
                state.setArmedDisplayValue(grain)
                state.endGesture()
                await session.flushPendingSidecarWrite()
                XCTAssertNil(session.sidecarError)
                let xml = try String(contentsOf: sidecar, encoding: .utf8)
                // History contains older settings. Check only the active description.
                let description = try XCTUnwrap(xml.components(separatedBy: "<rdf:Description").dropFirst().first)
                let attributes = description.prefix { $0 != ">" }
                XCTAssertEqual(attributes.contains("papp:FilmGrain="), grain != 1.46)
                XCTAssertTrue(XMPParser.parsePassthrough(xml).unknownAttributes.allSatisfy {
                    !["papp:FilmLook", "papp:FilmStrength", "papp:FilmGrain"].contains($0.name)
                })
                let reopened = EditSession(asset: AssetRef(url: raw))
                await reopened.loadSidecar()
                XCTAssertEqual(reopened.model.filmLook, id)
                XCTAssertEqual(reopened.model.filmGrain, grain)
                XCTAssertEqual(reopened.model.filmStrength, 73)
            }
        }
        XCTAssertEqual(try Data(contentsOf: source), try Data(contentsOf: raw))
    }

    func testCommittingStrengthAtOneHundredKeepsTheLookArmed() {
        let state = makeState()
        // Mirrors EditorFilmLooks.selectLook: commit boundary, then the write.
        state.commit()
        state.session.model.filmLook = "kodak_portra_400"
        XCTAssertEqual(state.session.model.filmStrength, 100, "fresh model starts at the canonical default")

        // Drag the strength slider down, then back up to exactly 100 (the
        // field's own default value) and release.
        dragStrength(state, to: 80)
        dragStrength(state, to: 100)
        state.commit()

        XCTAssertEqual(
            state.session.model.filmLook, "kodak_portra_400",
            "committing strength back to its default (100) must not clear the chosen look")
        XCTAssertEqual(state.session.model.filmStrength, 100)
    }

    /// The look is selected fresh (strength already sitting at its 100
    /// default) and the user drags straight to 100 without ever leaving it
    /// — the simplest form of the reported repro.
    func testSelectingALookThenCommittingAtDefaultStrengthStaysArmed() {
        let state = makeState()
        state.commit()
        state.session.model.filmLook = "kodak_portra_400"

        dragStrength(state, to: 100)
        state.commit()

        XCTAssertEqual(state.session.model.filmLook, "kodak_portra_400")
        XCTAssertEqual(state.session.model.filmStrength, 100)
    }

    /// The resolved GPU-live lattice must still be present after the same
    /// sequence — pins the render-facing half of the contract, not just the
    /// model field.
    func testResolvedLatticeSurvivesACommitAtDefaultStrength() async {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent(UUID().uuidString)
            .appendingPathExtension("dng")
        let session = EditSession(
            asset: AssetRef(url: url),
            filmLutStore: FilmLutStore(bundle: .module)
        )
        let state = EditorState(session: session, armedGroup: .effects, armedTool: .filmLook)

        state.commit()
        state.session.model.filmLook = "test_lut"
        dragStrength(state, to: 80)
        dragStrength(state, to: 100)
        state.commit()

        let driver = GpuLiveDriver()
        await session.syncFilmLutForPresent(driver: driver)

        XCTAssertNotNil(
            driver.currentFilmLutKey,
            "the resolved lattice must still be pushed to the driver after a commit at strength 100")
        XCTAssertEqual(driver.currentFilmLutKey, FilmLutStore.fnv1aHash("test_lut"))
    }
}
