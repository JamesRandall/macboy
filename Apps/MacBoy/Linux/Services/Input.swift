import BoyKit
import CGtk
import CSDL3
import Foundation
import Observation

/// The keyboard and the computer's game controllers (through SDL), as the console's buttons.
@MainActor @Observable
final class InputCenter {
    static let shared = InputCenter()
    @ObservationIgnored private var keys: Set<UInt16> = []
    @ObservationIgnored private weak var host: EmulatorHost?
    @ObservationIgnored private var pads: [(id: SDL_JoystickID, pad: OpaquePointer)] = []
    /// What the controllers call themselves.
    private(set) var names: [String] = []

    private init() {
        guard SDL.controllers else { return }
        // SDL's events, looked for often enough for a controller.
        g_timeout_add(8, { _ in MainActor.assumeIsolated { InputCenter.shared.look() }; return 1 }, nil)
    }

    private func look() {
        var e = SDL_Event(), changed = false
        while SDL_PollEvent(&e) {
            switch SDL_EventType(rawValue: e.type) {
            case SDL_EVENT_GAMEPAD_ADDED:
                if let p = SDL_OpenGamepad(e.gdevice.which) { pads.append((e.gdevice.which, p)) }
                refresh()
            case SDL_EVENT_GAMEPAD_REMOVED:
                if let i = pads.firstIndex(where: { $0.id == e.gdevice.which }) { SDL_CloseGamepad(pads.remove(at: i).pad) }
                refresh()
            case SDL_EVENT_GAMEPAD_AXIS_MOTION, SDL_EVENT_GAMEPAD_BUTTON_DOWN, SDL_EVENT_GAMEPAD_BUTTON_UP: changed = true
            default: break
            }
        }
        if changed { update() }
    }
    private func refresh() {
        names = pads.map { SDL_GetGamepadName($0.pad).map { String(cString: $0) } ?? "Controller" }
        update()
    }

    func attach(_ h: EmulatorHost?) { host = h; update() }

    func key(_ code: UInt16, down: Bool) -> Bool {
        guard AppSettings.shared.keyMap[code] != nil else { return false }
        if down { keys.insert(code) } else { keys.remove(code) }
        update()
        return true
    }
    func releaseKeys() { keys.removeAll(); update() }

    func update() {
        let map = AppSettings.shared.keyMap
        var b: PadButtons = [], lean = (x: 0.0, y: 0.0)
        for k in keys {
            guard let a = map[k] else { continue }
            if let x = a.button { b.insert(x) }
            if let l = a.lean { lean = (lean.x + l.x, lean.y + l.y) }
        }
        // (The second controller's the second player's, if it's a Super Game Boy: on the others it does nothing.)
        for (i, c) in pads.prefix(2).enumerated() {
            let held = read(c.pad)
            b.insert(i == 0 ? held : held.second)
            if i == 0 { lean = (lean.x + axis(c.pad, SDL_GAMEPAD_AXIS_RIGHTX), lean.y + axis(c.pad, SDL_GAMEPAD_AXIS_RIGHTY)) }
        }
        host?.setInput(b, leaning: lean)
    }

    /// The first controller shakes as hard as the cartridge would, if it can. (It's told ten times a second.)
    func shake(_ v: Double) {
        guard let p = pads.first?.pad, v > 0 || shaking else { return }
        shaking = v > 0
        SDL_RumbleGamepad(p, UInt16(min(1, v) * 65535), UInt16(min(1, v) * 40000), v > 0 ? 250 : 0)
    }
    @ObservationIgnored private var shaking = false

    private func axis(_ p: OpaquePointer, _ a: SDL_GamepadAxis) -> Double {
        let v = Double(SDL_GetGamepadAxis(p, a)) / 32767
        return abs(v) < 0.12 ? 0 : max(-1, v)
    }
    private func read(_ p: OpaquePointer) -> PadButtons {
        // By where they are, and not what they're called.
        let buttons: [(SDL_GamepadButton, PadButtons)] = [
            (SDL_GAMEPAD_BUTTON_SOUTH, .b), (SDL_GAMEPAD_BUTTON_EAST, .a), (SDL_GAMEPAD_BUTTON_WEST, .b), (SDL_GAMEPAD_BUTTON_NORTH, .a),
            (SDL_GAMEPAD_BUTTON_START, .start), (SDL_GAMEPAD_BUTTON_BACK, .select),
            (SDL_GAMEPAD_BUTTON_DPAD_UP, .up), (SDL_GAMEPAD_BUTTON_DPAD_DOWN, .down), (SDL_GAMEPAD_BUTTON_DPAD_LEFT, .left), (SDL_GAMEPAD_BUTTON_DPAD_RIGHT, .right),
        ]
        var held: PadButtons = []
        for (b, x) in buttons where SDL_GetGamepadButton(p, b) { held.insert(x) }
        let x = axis(p, SDL_GAMEPAD_AXIS_LEFTX), y = axis(p, SDL_GAMEPAD_AXIS_LEFTY)
        if x < -0.5 { held.insert(.left) }
        if x > 0.5 { held.insert(.right) }
        if y < -0.5 { held.insert(.up) }
        if y > 0.5 { held.insert(.down) }
        return held
    }
}
