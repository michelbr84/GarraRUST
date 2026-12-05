import 'dart:async';
import 'dart:typed_data';

import 'package:audioplayers/audioplayers.dart';

/// Plays one piece of synthesized speech and says when it is over (#2066).
///
/// The contract that matters is the future of [play]: it completes when the
/// audio has played **to the end**, or when [stop] cut it short — never when
/// playback merely started. Voice mode chains pieces on it, so a future that
/// resolved early would start the next sentence over the current one, and
/// one that never resolved would hang the conversation.
abstract interface class SpeechPlayer {
  Future<void> play(Uint8List audio);

  /// Cuts the current piece short; its [play] future then completes.
  Future<void> stop();

  Future<void> dispose();
}

/// [SpeechPlayer] over `audioplayers` (MediaPlayer on Android).
class AudioplayersSpeechPlayer implements SpeechPlayer {
  final AudioPlayer _player = AudioPlayer();
  StreamSubscription<void>? _completeSub;
  Completer<void>? _done;

  @override
  Future<void> play(Uint8List audio) async {
    await stop();
    final done = Completer<void>();
    _done = done;
    // A native playback error (bad WAV, decoder gone) arrives as an error on
    // the event stream, not as a completion: without `onError` the future
    // would wait forever for an end that never comes.
    _completeSub ??= _player.onPlayerComplete.listen(
      (_) => _finish(),
      onError: (Object e, StackTrace st) => _fail(e, st),
    );
    try {
      await _player.play(BytesSource(audio, mimeType: 'audio/wav'));
    } catch (e, st) {
      if (identical(_done, done)) _done = null;
      if (!done.isCompleted) done.completeError(e, st);
    }
    return done.future;
  }

  void _finish() {
    final done = _done;
    _done = null;
    if (done != null && !done.isCompleted) done.complete();
  }

  void _fail(Object error, StackTrace st) {
    final done = _done;
    _done = null;
    if (done != null && !done.isCompleted) done.completeError(error, st);
  }

  @override
  Future<void> stop() async {
    if (_done == null) return;
    _finish();
    await _player.stop();
  }

  @override
  Future<void> dispose() async {
    _finish();
    await _completeSub?.cancel();
    await _player.dispose();
  }
}
