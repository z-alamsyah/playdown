// A file as it is, of any size, from this computer or another one of the group:
// `GET /file` on the engine's socket (contract/CONTRACT.md, K3).

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../data/sample/data.dart' show thisNode;
import '../state/sources.dart' show Refused;

/// Speaks HTTP to the engine on its socket.
HttpClient overSocket(String path) =>
    HttpClient()
      ..connectionFactory = (_, _, _) => Socket.startConnect(InternetAddress(path, type: InternetAddressType.unix), 0);

/// Another computer says within a minute that it begins, or that it is gone.
const _begins = Duration(seconds: 70), _goesOn = Duration(seconds: 40);

/// Gives the bytes of [path] on [node] to [take], with how many there are. They
/// are all there when it returns. [Refused] in the words of the engine.
Future<T> fetchFile<T>(
  String socket,
  String node,
  String path,
  Future<T> Function(Stream<List<int>> data, int size) take,
) async {
  final client = overSocket(socket);
  try {
    final ask = await client.getUrl(Uri.http('localhost', '/file', {'path': path, if (node != thisNode) 'node': node}));
    final res = await ask.close().timeout(_begins);
    if (res.statusCode == HttpStatus.ok) return await take(res.timeout(_goesOn), res.contentLength);
    final why = await utf8.decodeStream(res).timeout(_goesOn);
    // An engine of before 2.0.3 has nothing at that address.
    throw Refused(why.isEmpty ? 'The engine that runs is an older one: restart it' : _sentence(why));
  } on TimeoutException {
    throw const Refused('That computer does not answer');
  } on FileSystemException catch (e) {
    throw Refused(_sentence(e.osError?.message ?? e.message));
  } on IOException {
    throw const Refused('The connection broke off');
  } finally {
    client.close(force: true);
  }
}

String _sentence(String words) => words[0].toUpperCase() + words.substring(1);
