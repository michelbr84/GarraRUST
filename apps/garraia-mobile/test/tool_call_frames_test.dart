import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:garraia_mobile/providers/streaming_reply_provider.dart';
import 'package:garraia_mobile/runtime/chat_event.dart';

/// #1915: the `tool_started` / `tool_finished` frames carry `call_id` (#1981)
/// and `tool_finished` carries a classified `outcome` (#1953). The app used to
/// drop both.
void main() {
  group('tool frames', () {
    test('tool_started reads call_id', () {
      final started =
          ChatEvent.tryParse(
                '{"type":"tool_started","name":"bash","detail":"ls",'
                '"call_id":"call-1"}',
              )
              as ChatToolStarted;
      expect(started.name, 'bash');
      expect(started.detail, 'ls');
      expect(started.callId, 'call-1');
    });

    test('tool_finished reads call_id and the classified outcome', () {
      final finished =
          ChatEvent.tryParse(
                '{"type":"tool_finished","name":"bash","success":false,'
                '"call_id":"call-1","outcome":"denied_by_policy"}',
              )
              as ChatToolFinished;
      expect(finished.callId, 'call-1');
      expect(finished.success, isFalse);
      expect(finished.outcome, ToolOutcome.deniedByPolicy);
    });

    test('every outcome code round-trips', () {
      for (final outcome in ToolOutcome.values) {
        final finished =
            ChatEvent.tryParse(
                  '{"type":"tool_finished","name":"t","success":false,'
                  '"outcome":"${outcome.wire}"}',
                )
                as ChatToolFinished;
        expect(finished.outcome, outcome, reason: outcome.wire);
      }
    });

    test('a gateway without the fields still yields the frames', () {
      final started =
          ChatEvent.tryParse('{"type":"tool_started","name":"bash"}')
              as ChatToolStarted;
      expect(started.callId, isNull);

      final finished =
          ChatEvent.tryParse(
                '{"type":"tool_finished","name":"bash","success":true}',
              )
              as ChatToolFinished;
      expect(finished.callId, isNull);
      expect(finished.outcome, isNull);
      expect(finished.success, isTrue);
    });

    test('an unknown or malformed outcome is null, not an exception', () {
      final unknown =
          ChatEvent.tryParse(
                '{"type":"tool_finished","name":"t","success":false,'
                '"outcome":"teleported"}',
              )
              as ChatToolFinished;
      expect(unknown.outcome, isNull);

      final malformed =
          ChatEvent.tryParse(
                '{"type":"tool_finished","name":"t","success":false,'
                '"outcome":7,"call_id":42}',
              )
              as ChatToolFinished;
      expect(malformed.outcome, isNull);
      expect(malformed.callId, isNull);
    });

    test('an empty call_id is no id', () {
      final started =
          ChatEvent.tryParse(
                '{"type":"tool_started","name":"bash","call_id":""}',
              )
              as ChatToolStarted;
      expect(started.callId, isNull);
      final finished =
          ChatEvent.tryParse(
                '{"type":"tool_finished","name":"bash","success":true,'
                '"call_id":""}',
              )
              as ChatToolFinished;
      expect(finished.callId, isNull);
    });

    test('only a cancelled call has no observed result', () {
      for (final outcome in ToolOutcome.values) {
        expect(
          outcome.resultObserved,
          outcome != ToolOutcome.cancelled,
          reason: outcome.wire,
        );
      }
    });
  });

  group('tool chip pairing', () {
    late ProviderContainer container;
    late StreamingReplyState streaming;
    StreamingReply read() => container.read(streamingReplyStateProvider);

    setUp(() {
      container = ProviderContainer();
      streaming = container.read(streamingReplyStateProvider.notifier);
      streaming.start();
    });
    tearDown(() => container.dispose());

    test('the finish of the call on screen clears the chip', () {
      streaming.toolStarted('bash', callId: 'call-1');
      expect(read().tool, 'bash');
      expect(read().toolCallId, 'call-1');

      streaming.toolFinished(callId: 'call-1');
      expect(read().tool, isNull);
      expect(read().toolCallId, isNull);
    });

    test('the finish of another call leaves the running one on screen', () {
      streaming.toolStarted('web_fetch', callId: 'call-2');
      streaming.toolFinished(callId: 'call-1');
      expect(read().tool, 'web_fetch');
      expect(read().toolCallId, 'call-2');
    });

    test('without ids the chip clears as before', () {
      streaming.toolStarted('bash');
      streaming.toolFinished();
      expect(read().tool, isNull);

      // One side with an id and the other without: nothing to pair on, so
      // the finish closes what is on screen.
      streaming.toolStarted('bash', callId: 'call-3');
      streaming.toolFinished();
      expect(read().tool, isNull);

      streaming.toolStarted('bash');
      streaming.toolFinished(callId: 'call-4');
      expect(read().tool, isNull);
    });

    test('a new call replaces the id of the previous one', () {
      streaming.toolStarted('bash', callId: 'call-1');
      streaming.toolStarted('file_read');
      expect(read().toolCallId, isNull);
      // The stale id is gone, so this finish is not mistaken for another
      // call's and the chip clears.
      streaming.toolFinished(callId: 'call-9');
      expect(read().tool, isNull);
    });

    test('text keeps flowing without touching the chip', () {
      streaming.toolStarted('bash', callId: 'call-1');
      streaming.appendDelta('oi');
      expect(read().text, 'oi');
      expect(read().tool, 'bash');
      expect(read().toolCallId, 'call-1');
    });
  });
}
