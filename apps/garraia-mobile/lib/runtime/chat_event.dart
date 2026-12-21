import 'dart:convert';

import '../l10n/l10n.dart';

/// One event of an assistant turn, as it happens.
///
/// The gateway streams a turn frame by frame over `/ws`
/// (`crates/garraia-gateway/src/ws.rs`): `delta` for each chunk of text,
/// `tool_started` / `tool_finished` around a tool call, then exactly one
/// terminator — `message` when the turn completed, `stopped` when it was
/// cancelled, `error` when the agent failed.
///
/// The hierarchy is sealed so a `switch` over it is exhaustive at compile
/// time: a frame type added here cannot be forgotten at a consumer.
sealed class ChatEvent {
  const ChatEvent();

  /// Parses one server frame, or returns `null` for anything this client does
  /// not understand.
  ///
  /// Returning `null` rather than throwing is the point: the gateway may grow
  /// a frame type before the app ships support for it, and a stranger on the
  /// wire must never take the turn down. Handshake frames (`connected`,
  /// `resumed`) are consumed by the transport and are unknown here too.
  ///
  /// [l10n] supplies the copy for the one failure this client has to describe
  /// itself — an `error` frame with no `message` (#1178). Without it the
  /// fallback is English; the runtime's own message is never translated.
  static ChatEvent? tryParse(String raw, {AppLocalizations? l10n}) {
    final Object? decoded;
    try {
      decoded = jsonDecode(raw);
    } on FormatException {
      return null;
    }
    if (decoded is! Map<String, dynamic>) return null;

    switch (_string(decoded['type'])) {
      case 'delta':
        final content = _string(decoded['content']);
        return content == null ? null : ChatDelta(content);

      case 'tool_started':
        final name = _string(decoded['name']);
        return name == null
            ? null
            : ChatToolStarted(
                name: name,
                detail: _string(decoded['detail']),
                callId: _callId(decoded['call_id']),
              );

      case 'tool_finished':
        final name = _string(decoded['name']);
        return name == null
            ? null
            : ChatToolFinished(
                name: name,
                success: decoded['success'] == true,
                summary: _string(decoded['summary']),
                callId: _callId(decoded['call_id']),
                outcome: ToolOutcome.fromWire(_string(decoded['outcome'])),
              );

      case 'message':
        final content = _string(decoded['content']);
        return content == null ? null : ChatCompleted(content);

      case 'stopped':
        return const ChatStopped();

      case 'error':
        final message = _string(decoded['message']);
        if (message != null) return ChatFailed(message);
        // The first supported locale is the documented fallback (English).
        final strings = l10n ?? lookupAppLocalizations(supportedLocales.first);
        return ChatFailed(
          strings.chatErrorRuntimeReported,
          kind: ChatFailureKind.runtimeError,
        );

      default:
        return null;
    }
  }

  /// `null` unless the value really is a string. A frame carrying a number
  /// where a string belongs is a malformed frame, not a cast to force.
  static String? _string(Object? value) => value is String ? value : null;

  /// The gateway sends `"call_id": ""` when the provider gave no id, and its
  /// API reference says to pair such calls by frame order. An empty id is
  /// therefore no id: `null`, so it never pairs with anything.
  static String? _callId(Object? value) {
    final id = _string(value);
    return id == null || id.isEmpty ? null : id;
  }
}

/// A chunk of assistant text. Chunks concatenate in arrival order.
final class ChatDelta extends ChatEvent {
  final String content;
  const ChatDelta(this.content);
}

/// How a tool call ended, as the gateway classifies it (`outcome` on the
/// `tool_finished` frame, #1915).
///
/// `success: false` alone covers a failure, a timeout, a policy refusal and a
/// call that is waiting for a human — which is not a failure at all. The
/// outcome tells them apart. [wire] is the exact code the runtime emits
/// (`DesfechoDaChamada::codigo` in `crates/garraia-agents/src/turn_events.rs`);
/// `crates/garraia-gateway/tests/mobile_desfecho_da_chamada.rs` fails when the
/// two lists drift apart, in either direction.
enum ToolOutcome {
  success('success'),
  error('error'),
  timeout('timeout'),
  deniedByPolicy('denied_by_policy'),
  unavailable('unavailable'),
  breakerRefused('breaker_refused'),
  awaitingConfirmation('awaiting_confirmation'),
  loopBlocked('loop_blocked'),
  budgetExhausted('budget_exhausted'),
  cancelled('cancelled');

  const ToolOutcome(this.wire);

  /// The code on the wire.
  final String wire;

  /// The outcome named by [code], or `null` when the frame carries none (a
  /// gateway older than the field) or one this client does not know yet. A
  /// newer gateway must not take the frame down — the call still ended.
  static ToolOutcome? fromWire(String? code) {
    if (code == null) return null;
    for (final outcome in values) {
      if (outcome.wire == code) return outcome;
    }
    return null;
  }

  /// Whether the runtime saw how the call ended. Only [cancelled] is unseen:
  /// the turn dropped with the call in flight, so "it failed" would be a
  /// claim nobody observed (`DesfechoDaChamada::resultado_observado`).
  bool get resultObserved => this != cancelled;
}

/// A tool call started. [detail] is a short human-readable argument summary.
///
/// [callId] pairs this frame with its `tool_finished` (#1981). It is `null`
/// when the gateway predates the field.
final class ChatToolStarted extends ChatEvent {
  final String name;
  final String? detail;
  final String? callId;
  const ChatToolStarted({required this.name, this.detail, this.callId});
}

/// A tool call finished. The tool's full output is deliberately not on the
/// wire — the frame says it ended, it does not carry the result.
///
/// [success] is kept for gateways that send nothing else; [outcome] is the
/// classified ending when the gateway sends one, `null` otherwise.
final class ChatToolFinished extends ChatEvent {
  final String name;
  final bool success;
  final String? summary;
  final String? callId;
  final ToolOutcome? outcome;
  const ChatToolFinished({
    required this.name,
    required this.success,
    this.summary,
    this.callId,
    this.outcome,
  });
}

/// The turn completed. [content] is the whole reply, authoritative over the
/// concatenated deltas.
final class ChatCompleted extends ChatEvent {
  final String content;
  const ChatCompleted(this.content);
}

/// The turn was cancelled. Whatever arrived before this is what the user saw,
/// and it is kept — the server does not persist a cancelled turn, so dropping
/// it here would erase text the user already read.
final class ChatStopped extends ChatEvent {
  const ChatStopped();
}

/// Why a turn failed — so a consumer can tell the runtime's own words (shown
/// verbatim) from a failure this client had to describe itself.
enum ChatFailureKind {
  /// An `error` frame carrying the runtime's message.
  serverMessage,

  /// An `error` frame with no message; [ChatFailed.message] is the app's copy.
  runtimeError,

  /// The socket closed after the message was submitted and before a
  /// terminator arrived; [ChatFailed.message] is the app's copy.
  connectionDropped,

  /// The transport threw after the message was submitted;
  /// [ChatFailed.message] is the exception text.
  transportError,
}

/// The runtime failed mid-turn, or the transport did.
final class ChatFailed extends ChatEvent {
  /// What to show. Already in the app's language for every [kind] except
  /// [ChatFailureKind.serverMessage], which is the runtime's own text.
  final String message;
  final ChatFailureKind kind;
  const ChatFailed(this.message, {this.kind = ChatFailureKind.serverMessage});
}

/// The gateway answered the handshake with a different session than the one
/// asked for — it does that when a resume fails, creating a fresh session
/// instead. The app has to follow, otherwise the next history load reads a
/// session the reply never went to.
final class ChatSessionChanged extends ChatEvent {
  final String sessionId;
  const ChatSessionChanged(this.sessionId);
}
