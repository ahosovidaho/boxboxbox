import AVFoundation
import BoxCore
import SwiftUI
import UIKit

/// Says the race engineer's calls aloud in Czech and taps the hand; what and when decides
/// `CallBook`. Other sound (music, a podcast) is lowered only while it speaks.
@MainActor
final class Announcer: NSObject, ObservableObject {
    @AppStorage("voice") var voice = true
    private let synth = AVSpeechSynthesizer()
    private var book = CallBook()

    override init() {
        super.init()
        synth.delegate = self
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .voicePrompt, options: [.duckOthers, .mixWithOthers])
    }

    func update(_ s: Snapshot) {
        for line in book.lines(s) {
            if line.urgent {
                UINotificationFeedbackGenerator().notificationOccurred(.warning)
                // Box now: nothing else may be finished first
                synth.stopSpeaking(at: .word)
            }
            say(line.text)
        }
    }

    func say(_ text: String) {
        guard voice else { return }
        try? AVAudioSession.sharedInstance().setActive(true)
        let u = AVSpeechUtterance(string: Speech.spoken(text))
        u.voice = AVSpeechSynthesisVoice(language: "cs-CZ")
        u.rate = AVSpeechUtteranceDefaultSpeechRate * 1.05
        synth.speak(u)
    }

    /// Quiet again: the other sound gets its volume back.
    private func release() {
        guard !synth.isSpeaking else { return }
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}

extension Announcer: AVSpeechSynthesizerDelegate {
    nonisolated func speechSynthesizer(_: AVSpeechSynthesizer, didFinish _: AVSpeechUtterance) {
        Task { @MainActor in self.release() }
    }

    nonisolated func speechSynthesizer(_: AVSpeechSynthesizer, didCancel _: AVSpeechUtterance) {
        Task { @MainActor in self.release() }
    }
}
