import 'package:flutter/material.dart';

import '../l10n/l10n.dart';
import '../providers/voice_conversation_provider.dart';

/// The strip above the input bar while voice conversation mode is on
/// (#2066): says whether the app is listening or speaking, and while it
/// speaks, offers the one control that matters — stop.
class VoiceModeBanner extends StatelessWidget {
  final VoiceModeStatus status;
  final VoidCallback onStopSpeaking;

  const VoiceModeBanner({
    super.key,
    required this.status,
    required this.onStopSpeaking,
  });

  @override
  Widget build(BuildContext context) {
    if (status == VoiceModeStatus.off) return const SizedBox.shrink();
    final cs = Theme.of(context).colorScheme;
    final l10n = context.l10n;
    final speaking = status == VoiceModeStatus.speaking;
    return Container(
      key: const ValueKey('voice-mode-banner'),
      width: double.infinity,
      color: cs.primaryContainer.withValues(alpha: 0.35),
      padding: const EdgeInsets.fromLTRB(16, 6, 8, 6),
      child: Row(
        children: [
          Icon(
            speaking ? Icons.volume_up_rounded : Icons.record_voice_over,
            size: 18,
            color: cs.primary,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              speaking
                  ? l10n.chatVoiceModeSpeaking
                  : l10n.chatVoiceModeListening,
              style: Theme.of(context).textTheme.bodySmall,
            ),
          ),
          if (speaking)
            TextButton.icon(
              key: const ValueKey('stop-speaking'),
              onPressed: onStopSpeaking,
              icon: const Icon(Icons.stop_rounded, size: 18),
              label: Text(l10n.chatVoiceModeStopSpeaking),
            ),
        ],
      ),
    );
  }
}
