/// What voice conversation mode reads aloud from a reply (#2066).
///
/// The reply on screen is Markdown; read verbatim, a TTS server would spell
/// out asterisks, hashes and whole code blocks. So the spoken copy drops the
/// markup and the fenced code, keeps the words, and is cut into pieces of at
/// most [maxChars] characters along sentence boundaries. Each piece is one
/// `POST /api/tts`: short enough that the first sentence starts playing
/// quickly, and far under the gateway's 32 KiB text cap (`MAX_TEXT_BYTES`)
/// even when every character is four UTF-8 bytes.
library;

/// Default size of one spoken piece, in characters.
const kSpeechChunkMaxChars = 400;

final _fencedCode = RegExp(r'```[\s\S]*?(```|$)');
final _link = RegExp(r'!?\[([^\]]*)\]\([^)]*\)');
final _lineMarker = RegExp(r'^\s{0,3}(#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)');
final _emphasis = RegExp(r'(\*\*|__|\*|~~|`)');
final _sentenceEnd = RegExp(r'(?<=[.!?…])\s+');
final _spaces = RegExp(r'\s+');

/// The words of [markdown] as they should be spoken, one line per paragraph
/// or list item, with no markup left.
String speechText(String markdown) {
  final withoutCode = markdown.replaceAll(_fencedCode, '\n');
  final lines = <String>[];
  for (final raw in withoutCode.split('\n')) {
    final line = raw
        .replaceAllMapped(_link, (m) => m[1] ?? '')
        .replaceFirst(_lineMarker, '')
        .replaceAll(_emphasis, '')
        .replaceAll(_spaces, ' ')
        .trim();
    if (line.isNotEmpty) lines.add(line);
  }
  return lines.join('\n');
}

/// [reply] cut into the pieces voice mode synthesizes, in reading order.
///
/// Every word of [speechText] lands in exactly one piece, so playing the
/// pieces back to back speaks the whole reply. Empty when there is nothing
/// to say (a reply that was only code, say).
List<String> speechChunks(String reply, {int maxChars = kSpeechChunkMaxChars}) {
  assert(maxChars > 0);
  final sentences = <String>[];
  for (final line in speechText(reply).split('\n')) {
    for (final sentence in line.split(_sentenceEnd)) {
      final s = sentence.trim();
      if (s.isEmpty) continue;
      sentences.addAll(_splitLong(s, maxChars));
    }
  }

  final chunks = <String>[];
  final current = StringBuffer();
  for (final s in sentences) {
    if (current.isNotEmpty && current.length + 1 + s.length > maxChars) {
      chunks.add(current.toString());
      current.clear();
    }
    if (current.isNotEmpty) current.write(' ');
    current.write(s);
  }
  if (current.isNotEmpty) chunks.add(current.toString());
  return chunks;
}

/// A sentence longer than [maxChars], cut at the last space that fits (or
/// mid-word when a single word is longer than the limit).
Iterable<String> _splitLong(String sentence, int maxChars) sync* {
  var rest = sentence;
  while (rest.length > maxChars) {
    var cut = rest.lastIndexOf(' ', maxChars);
    if (cut <= 0) {
      cut = maxChars;
      // Never between the two halves of a surrogate pair (an emoji).
      final unit = rest.codeUnitAt(cut - 1);
      if (cut > 1 && unit >= 0xD800 && unit <= 0xDBFF) cut--;
    }
    yield rest.substring(0, cut).trim();
    rest = rest.substring(cut).trim();
  }
  if (rest.isNotEmpty) yield rest;
}
