import 'dart:async';
import 'dart:typed_data';

import 'package:riverpod_annotation/riverpod_annotation.dart';

import '../runtime/garra_connection.dart';
import '../runtime/runtime_providers.dart';
import '../services/speech_player.dart';
import '../services/speech_text.dart';

part 'voice_conversation_provider.g.dart';

/// Where voice conversation mode is (#2066).
enum VoiceModeStatus {
  /// Mode off: the chat is the plain text chat.
  off,

  /// Mode on, waiting for the user to speak (or for the agent to answer).
  ready,

  /// Mode on, the reply is being played aloud.
  speaking,
}

/// How one [VoiceConversation.speak] ended.
enum SpeakOutcome {
  /// Every piece of the reply played to the end.
  completed,

  /// The user stopped it, turned the mode off, or a newer reply took over.
  interrupted,

  /// The runtime has no TTS at all (voice mode off on the gateway).
  unavailable,

  /// Synthesis or playback failed partway.
  failed,
}

/// The audio output voice mode plays through. Overridden in tests with a
/// fake whose `play` completes when the test says the audio ended.
@riverpod
SpeechPlayer speechPlayer(Ref ref) {
  final player = AudioplayersSpeechPlayer();
  ref.onDispose(player.dispose);
  return player;
}

/// Voice conversation mode for the chat: turns replies into speech and
/// plays them **to the end** unless the user stops them.
///
/// The text side is untouched — the reply is committed to the chat exactly
/// as in text mode, and only then handed to [speak]. A failure here costs
/// the audio, never the text.
@riverpod
class VoiceConversation extends _$VoiceConversation {
  /// Bumped by every [speak], [stopSpeaking] and [disable]: a loop that sees
  /// a different value than the one it started with has been superseded and
  /// must not touch the player or the state again.
  int _generation = 0;

  @override
  VoiceModeStatus build() {
    // Keep the player alive as long as the mode is; leaving the chat
    // disposes both, which also silences whatever was playing.
    ref.watch(speechPlayerProvider);
    ref.onDispose(() => _generation++);
    return VoiceModeStatus.off;
  }

  bool get enabled => state != VoiceModeStatus.off;

  void enable() {
    if (state == VoiceModeStatus.off) state = VoiceModeStatus.ready;
  }

  /// Turns the mode off and silences any reply being spoken.
  Future<void> disable() async {
    _generation++;
    state = VoiceModeStatus.off;
    await ref.read(speechPlayerProvider).stop();
  }

  /// Stops the reply being spoken; the mode stays on.
  Future<void> stopSpeaking() async {
    _generation++;
    if (state == VoiceModeStatus.speaking) state = VoiceModeStatus.ready;
    await ref.read(speechPlayerProvider).stop();
  }

  /// Speaks [reply] piece by piece (see [speechChunks]) and completes once
  /// the last piece has finished playing, or as soon as it is interrupted.
  ///
  /// The next piece is synthesized while the current one plays, so a long
  /// reply has no gap between sentences; it is played only after the
  /// current one ended, so pieces never overlap.
  Future<SpeakOutcome> speak(String reply) async {
    if (!enabled) return SpeakOutcome.interrupted;
    final chunks = speechChunks(reply);
    if (chunks.isEmpty) return SpeakOutcome.completed;

    final generation = ++_generation;
    bool current() => generation == _generation && ref.mounted;

    final conn = ref.read(garraConnectionProvider);
    if (conn == null) return SpeakOutcome.failed;
    final player = ref.read(speechPlayerProvider);
    await player.stop();
    // `stop` crosses the platform channel: the user may have stopped, turned
    // the mode off or left the chat meanwhile. Writing `speaking` then would
    // switch a disabled mode back on (or throw on a disposed provider).
    if (!current()) return SpeakOutcome.interrupted;
    state = VoiceModeStatus.speaking;

    Future<Uint8List>? next = conn.synthesize(chunks.first);
    try {
      for (var i = 0; i < chunks.length; i++) {
        final audio = await next!;
        next = null;
        if (!current()) return SpeakOutcome.interrupted;
        if (i + 1 < chunks.length) next = conn.synthesize(chunks[i + 1]);
        await player.play(audio);
        if (!current()) return SpeakOutcome.interrupted;
      }
      return SpeakOutcome.completed;
    } on SpeechUnavailable {
      return current() ? SpeakOutcome.unavailable : SpeakOutcome.interrupted;
    } catch (_) {
      return current() ? SpeakOutcome.failed : SpeakOutcome.interrupted;
    } finally {
      // A prefetch nobody will await must not surface as an unhandled error.
      next?.ignore();
      if (current() && state == VoiceModeStatus.speaking) {
        state = VoiceModeStatus.ready;
      }
    }
  }
}
