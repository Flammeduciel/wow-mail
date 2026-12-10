import SwiftUI

/// Écran de vérification : prouve que le cœur Rust est bien branché.
/// `normalizeSubject`, `computeThreadKey`… viennent de Generated/wow_core.swift.
struct CoreCheckView: View {
    @State private var subject = "TR: Rép : Point hebdo"

    private var threadKey: String {
        computeThreadKey(
            input: ThreadingInput(
                messageIdHeader: nil,
                inReplyTo: nil,
                referencesHeader: nil,
                subject: subject
            ),
            knownThreadByMessageId: [:]
        )
    }

    var body: some View {
        Form {
            Section("Wow core \(coreVersion())") {
                TextField("Sujet", text: $subject)
                LabeledContent("Normalisé", value: normalizeSubject(subject: subject))
                LabeledContent("Clé de fil", value: threadKey)
            }
        }
    }
}
