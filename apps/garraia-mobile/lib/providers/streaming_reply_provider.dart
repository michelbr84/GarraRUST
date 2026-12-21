import 'package:riverpod_annotation/riverpod_annotation.dart';

part 'streaming_reply_provider.g.dart';

/// The reply currently being streamed, and the tool it is waiting on.
///
/// It lives in its own provider for one reason: a delta arrives per token, and
/// if the growing text sat in `ChatMessages` every token would rebuild the
/// whole message list. Here only the widget watching this provider rebuilds,
/// and the list above it stays untouched until the turn ends.
class StreamingReply {
  /// Whether a turn is in flight. The chat screen watches this alone, so it
  /// rebuilds twice per turn rather than once per token.
  final bool active;

  /// Text accumulated from `delta` frames so far.
  final String text;

  /// Tool running right now, `null` between calls.
  final String? tool;

  /// Gateway id of the call in [tool], when the gateway sends one (#1981).
  /// Only the `tool_finished` carrying this id may clear the chip.
  final String? toolCallId;

  const StreamingReply({
    this.active = false,
    this.text = '',
    this.tool,
    this.toolCallId,
  });

  static const idle = StreamingReply();

  StreamingReply copyWith({bool? active, String? text}) => StreamingReply(
    active: active ?? this.active,
    text: text ?? this.text,
    tool: tool,
    toolCallId: toolCallId,
  );

  /// The tool chip now shows [name]. Starting a call replaces the id too —
  /// with a `null` id when the frame had none — so a stale id never outlives
  /// the call it belonged to.
  StreamingReply withTool(String name, {String? callId}) => StreamingReply(
    active: active,
    text: text,
    tool: name,
    toolCallId: callId,
  );

  StreamingReply clearTool() => StreamingReply(active: active, text: text);
}

/// Generated provider name: `streamingReplyStateProvider`.
@riverpod
class StreamingReplyState extends _$StreamingReplyState {
  @override
  StreamingReply build() => StreamingReply.idle;

  /// Marks a turn as started, dropping anything left from the previous one.
  void start() => state = const StreamingReply(active: true);

  void appendDelta(String chunk) =>
      state = state.copyWith(active: true, text: state.text + chunk);

  void toolStarted(String name, {String? callId}) =>
      state = state.withTool(name, callId: callId);

  /// Clears the tool chip — but only for the call it shows.
  ///
  /// When both the running call and the finished one carry an id and the ids
  /// differ, the frame closes some other call and the chip stays: the tool
  /// on screen is still running. Without an id on either side there is
  /// nothing to pair, and the chip clears as it always did, so an older
  /// gateway behaves exactly as before.
  void toolFinished({String? callId}) {
    final running = state.toolCallId;
    if (running != null && callId != null && running != callId) return;
    state = state.clearTool();
  }

  /// Ends the turn. The text is dropped because by now the caller has either
  /// committed it as a real message or decided not to.
  void finish() => state = StreamingReply.idle;
}
