// #2066 — voice conversation mode: the reply is spoken to the end, piece by
// piece, and only a deliberate stop cuts it short.
//
// The regression this file exists for is the one the web voice chat had
// (#2065): audio that starts and then dies. So the tests below do not stop
// at "playback started": the fake player only finishes a piece when the test
// says so, and the assertions are about what happens at and after the end.

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:garraia_mobile/providers/chat_provider.dart';
import 'package:garraia_mobile/providers/streaming_reply_provider.dart';
import 'package:garraia_mobile/providers/voice_conversation_provider.dart';
import 'package:garraia_mobile/runtime/chat_event.dart';
import 'package:garraia_mobile/runtime/garra_connection.dart';
import 'package:garraia_mobile/runtime/gateway_connection.dart';
import 'package:garraia_mobile/runtime/models.dart';
import 'package:garraia_mobile/runtime/runtime_config.dart';
import 'package:garraia_mobile/runtime/runtime_providers.dart';
import 'package:garraia_mobile/services/speech_player.dart';
import 'package:garraia_mobile/services/speech_text.dart';
import 'package:garraia_mobile/theme/garra_theme.dart';
import 'package:garraia_mobile/widgets/voice_mode_banner.dart';

import 'support/l10n_test_support.dart';

/// A runtime whose TTS "audio" is the UTF-8 of the text it was asked to say,
/// so the test can read back exactly what was played.
class _FakeConnection implements GarraConnection {
  final synthesized = <String>[];
  Object? synthError;
  List<ChatEvent> turn = const [];

  @override
  RuntimeMode get mode => RuntimeMode.cloud;

  @override
  Future<List<ChatMessage>> history(String? sessionId) async => const [];

  @override
  Stream<ChatEvent> sendMessageStreaming(String text, {String? sessionId}) =>
      Stream.fromIterable(turn);

  @override
  Future<Uint8List> synthesize(String text) async {
    synthesized.add(text);
    final error = synthError;
    if (error != null) throw error;
    return Uint8List.fromList(utf8.encode(text));
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

/// A player whose pieces end only when the test calls [finish] (or [fail]).
class _FakePlayer implements SpeechPlayer {
  final played = <String>[];
  final _pending = <Completer<void>>[];
  int stops = 0;

  /// When set, [stop] waits on it — the platform-channel round trip of the
  /// real player, during which anything else may run.
  Completer<void>? stopGate;

  bool get playing => _pending.isNotEmpty;

  @override
  Future<void> play(Uint8List audio) {
    expect(
      playing,
      isFalse,
      reason: 'a piece started while another was still playing',
    );
    played.add(utf8.decode(audio));
    final c = Completer<void>();
    _pending.add(c);
    return c.future;
  }

  /// The current piece played to its end.
  void finish() => _pending.removeAt(0).complete();

  void fail() => _pending.removeAt(0).completeError(StateError('decoder'));

  @override
  Future<void> stop() async {
    stops++;
    final gate = stopGate;
    if (gate != null) await gate.future;
    while (_pending.isNotEmpty) {
      _pending.removeAt(0).complete();
    }
  }

  @override
  Future<void> dispose() async {}
}

Future<void> settle() async {
  for (var i = 0; i < 10; i++) {
    await Future<void>.delayed(Duration.zero);
  }
}

/// Three sentences of ~150 characters: two pieces at the default size.
final _longReply = [
  for (final n in ['Primeira', 'Segunda', 'Terceira'])
    '$n frase da resposta, ${'longa o bastante para pesar no corte ' * 3}fim.',
].join(' ');

void main() {
  late _FakeConnection conn;
  late _FakePlayer player;
  late ProviderContainer container;

  setUp(() {
    conn = _FakeConnection();
    player = _FakePlayer();
    container = ProviderContainer(
      overrides: [
        garraConnectionProvider.overrideWithValue(conn),
        speechPlayerProvider.overrideWithValue(player),
      ],
    );
    // Hold the auto-dispose provider for the whole test, as the chat does.
    container.listen(voiceConversationProvider, (_, _) {});
  });

  tearDown(() => container.dispose());

  VoiceConversation voice() =>
      container.read(voiceConversationProvider.notifier);
  VoiceModeStatus status() => container.read(voiceConversationProvider);

  group('speechChunks', () {
    test('drops markup and code, keeps every word', () {
      const reply =
          '# Título\n\nUse **isto** e [aquilo](https://x.y).\n\n'
          '```bash\nrm -rf /tmp/x\n```\n\n- item um\n- `item` dois';
      expect(speechChunks(reply), [
        'Título Use isto e aquilo. item um item dois',
      ]);
    });

    test('a reply that is only code has nothing to say', () {
      expect(speechChunks('```\nfn main() {}\n```'), isEmpty);
    });

    test('cuts at sentence ends, every piece within the limit', () {
      final chunks = speechChunks(_longReply);
      expect(chunks.length, greaterThan(1));
      for (final c in chunks) {
        expect(c.length, lessThanOrEqualTo(kSpeechChunkMaxChars));
      }
      // Played back to back, the pieces are the whole reply.
      expect(chunks.join(' '), speechText(_longReply));
      expect(chunks.first, endsWith('fim.'));
    });

    test('a sentence longer than the limit is cut at spaces', () {
      final sentence = List.filled(50, 'palavra').join(' ');
      final chunks = speechChunks(sentence, maxChars: 60);
      expect(chunks.every((c) => c.length <= 60), isTrue);
      expect(chunks.join(' '), sentence);
    });

    test('a single word longer than the limit never splits an emoji', () {
      final word = 'a${'😀' * 10}';
      final chunks = speechChunks(word, maxChars: 4);
      expect(chunks.join(), word);
      for (final c in chunks) {
        // Valid UTF-16 on its own: encodes without a replacement char.
        expect(utf8.decode(utf8.encode(c)), isNot(contains('�')));
      }
    });
  });

  group('VoiceConversation.speak', () {
    test('plays every piece to the end, in order, one at a time', () async {
      voice().enable();
      final chunks = speechChunks(_longReply);
      expect(chunks.length, 2);

      var outcome = Completer<SpeakOutcome>();
      voice().speak(_longReply).then(outcome.complete);
      await settle();

      expect(status(), VoiceModeStatus.speaking);
      expect(player.played, [chunks[0]]);
      // The next piece is already being synthesized, but not played.
      expect(conn.synthesized, chunks);
      expect(outcome.isCompleted, isFalse);

      player.finish();
      await settle();
      // The end of the first piece is not the end of the reply.
      expect(player.played, chunks);
      expect(status(), VoiceModeStatus.speaking);
      expect(outcome.isCompleted, isFalse);

      player.finish();
      await settle();
      expect(await outcome.future, SpeakOutcome.completed);
      expect(status(), VoiceModeStatus.ready);
      expect(player.stops, 1, reason: 'only the reset before the first piece');
    });

    test('stop cuts the reply short and plays nothing more', () async {
      voice().enable();
      final outcome = voice().speak(_longReply);
      await settle();
      expect(player.playing, isTrue);

      await voice().stopSpeaking();
      expect(await outcome, SpeakOutcome.interrupted);
      await settle();
      expect(player.played, hasLength(1));
      expect(status(), VoiceModeStatus.ready);
    });

    test('turning the mode off silences the reply', () async {
      voice().enable();
      final outcome = voice().speak(_longReply);
      await settle();

      await voice().disable();
      expect(await outcome, SpeakOutcome.interrupted);
      expect(status(), VoiceModeStatus.off);
      expect(player.playing, isFalse);
    });

    test('a newer reply takes over the older one', () async {
      voice().enable();
      final first = voice().speak(_longReply);
      await settle();
      final second = voice().speak('Outra resposta.');
      expect(await first, SpeakOutcome.interrupted);
      await settle();
      expect(player.played.last, 'Outra resposta.');
      player.finish();
      expect(await second, SpeakOutcome.completed);
    });

    test(
      'turning the mode off while a new reply waits on stop keeps it off',
      () async {
        voice().enable();
        unawaited(voice().speak(_longReply));
        await settle();
        player.stopGate = Completer<void>();
        final second = voice().speak('Outra resposta.');
        await settle();
        // The user turns the mode off while `stop` is still on its way.
        final off = voice().disable();
        player.stopGate!.complete();
        await off;
        expect(await second, SpeakOutcome.interrupted);
        expect(status(), VoiceModeStatus.off);
        expect(player.played, isNot(contains('Outra resposta.')));
      },
    );

    test('nothing is spoken while the mode is off', () async {
      expect(await voice().speak('Oi.'), SpeakOutcome.interrupted);
      expect(conn.synthesized, isEmpty);
    });

    test('a runtime without TTS is reported as unavailable', () async {
      voice().enable();
      conn.synthError = const SpeechUnavailable();
      expect(await voice().speak('Oi.'), SpeakOutcome.unavailable);
      expect(status(), VoiceModeStatus.ready);
      expect(player.played, isEmpty);
    });

    test('a synthesis error is a failure, and the mode stays on', () async {
      voice().enable();
      conn.synthError = DioException(requestOptions: RequestOptions());
      expect(await voice().speak('Oi.'), SpeakOutcome.failed);
      expect(status(), VoiceModeStatus.ready);
    });

    test('a playback error is a failure, not a hang', () async {
      voice().enable();
      final outcome = voice().speak('Oi.');
      await settle();
      player.fail();
      expect(await outcome, SpeakOutcome.failed);
      expect(status(), VoiceModeStatus.ready);
    });
  });

  group('ChatMessages.send onReply', () {
    // What the chat screen keeps alive while a turn runs.
    setUp(() {
      container.listen(chatMessagesProvider, (_, _) {});
      container.listen(streamingReplyStateProvider, (_, _) {});
      container.listen(mascotStateProvider, (_, _) {});
    });

    test(
      'a completed turn hands its reply over, after it is in the chat',
      () async {
        conn.turn = const [ChatDelta('Oi'), ChatCompleted('Oi, tudo bem?')];
        await container.read(chatMessagesProvider.future);
        final replies = <String>[];
        List<ChatMessage>? atReply;
        await container
            .read(chatMessagesProvider.notifier)
            .send(
              'olá',
              onReply: (r) {
                replies.add(r);
                atReply = container.read(chatMessagesProvider).value;
              },
            );
        expect(replies, ['Oi, tudo bem?']);
        expect(atReply?.last.content, 'Oi, tudo bem?');
      },
    );

    test('a stopped turn is not spoken', () async {
      conn.turn = const [ChatDelta('Oi'), ChatStopped()];
      await container.read(chatMessagesProvider.future);
      final replies = <String>[];
      await container
          .read(chatMessagesProvider.notifier)
          .send('olá', onReply: replies.add);
      expect(replies, isEmpty);
    });
  });

  group('GatewayConnection.synthesize', () {
    GatewayConnection gateway(_Adapter adapter) {
      final dio = Dio(BaseOptions(baseUrl: 'http://127.0.0.1:3888'))
        ..httpClientAdapter = adapter;
      return GatewayConnection(
        mode: RuntimeMode.local,
        baseUrl: 'http://127.0.0.1:3888',
        dio: dio,
      );
    }

    test(
      'asks /api/tts without the text fallback and returns the audio',
      () async {
        final adapter = _Adapter(200, 'audio/wav', [82, 73, 70, 70]);
        final audio = await gateway(adapter).synthesize('Oi.');
        expect(audio, [82, 73, 70, 70]);
        expect(adapter.last!.path, '/api/tts');
        expect(adapter.last!.queryParameters, {'fallback': 'false'});
        expect(adapter.last!.data, {'text': 'Oi.'});
      },
    );

    test('503 means the runtime cannot speak at all', () {
      final adapter = _Adapter(
        503,
        'application/json',
        utf8.encode('{"error":"Voice mode is not enabled."}'),
      );
      expect(
        gateway(adapter).synthesize('Oi.'),
        throwsA(isA<SpeechUnavailable>()),
      );
    });

    test('a 200 that is not audio is never played', () {
      final adapter = _Adapter(
        200,
        'application/json',
        utf8.encode('{"text":"Oi.","fallback":true}'),
      );
      expect(gateway(adapter).synthesize('Oi.'), throwsFormatException);
    });
  });

  group('VoiceModeBanner', () {
    Future<void> pump(
      WidgetTester tester,
      VoiceModeStatus status,
      VoidCallback onStop,
    ) => tester.pumpWidget(
      MaterialApp(
        theme: garraTheme(),
        locale: testLocalePt,
        supportedLocales: supportedLocales,
        localizationsDelegates: localizationsDelegates,
        home: Scaffold(
          body: VoiceModeBanner(status: status, onStopSpeaking: onStop),
        ),
      ),
    );

    testWidgets('hidden while the mode is off', (tester) async {
      await pump(tester, VoiceModeStatus.off, () {});
      expect(find.byKey(const ValueKey('voice-mode-banner')), findsNothing);
    });

    testWidgets('listening has no stop button', (tester) async {
      final l10n = await loadL10n();
      await pump(tester, VoiceModeStatus.ready, () {});
      expect(find.text(l10n.chatVoiceModeListening), findsOneWidget);
      expect(find.byKey(const ValueKey('stop-speaking')), findsNothing);
    });

    testWidgets('speaking offers stop', (tester) async {
      final l10n = await loadL10n();
      var stopped = 0;
      await pump(tester, VoiceModeStatus.speaking, () => stopped++);
      expect(find.text(l10n.chatVoiceModeSpeaking), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('stop-speaking')));
      expect(stopped, 1);
    });
  });
}

/// Answers every request with one canned response and remembers the request.
class _Adapter implements HttpClientAdapter {
  final int status;
  final String contentType;
  final List<int> body;
  RequestOptions? last;

  _Adapter(this.status, this.contentType, this.body);

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    last = options;
    return ResponseBody.fromBytes(
      body,
      status,
      headers: {
        Headers.contentTypeHeader: [contentType],
      },
    );
  }

  @override
  void close({bool force = false}) {}
}
