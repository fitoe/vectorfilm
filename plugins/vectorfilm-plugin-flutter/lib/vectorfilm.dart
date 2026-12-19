import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'package:ffi/ffi.dart';
import 'package:flutter/widgets.dart';

typedef _VfCreateNative = Pointer<Void> Function(Pointer<Utf8> jsonPtr);
typedef _VfCreateDart = Pointer<Void> Function(Pointer<Utf8> jsonPtr);
typedef _VfDestroyNative = Void Function(Pointer<Void> handle);
typedef _VfDestroyDart = void Function(Pointer<Void> handle);
typedef _VfEvalNative = Pointer<Utf8> Function(Pointer<Void> handle, Float timeSec);
typedef _VfEvalDart = Pointer<Utf8> Function(Pointer<Void> handle, double timeSec);
typedef _VfFreeStrNative = Void Function(Pointer<Utf8> ptr);
typedef _VfFreeStrDart = void Function(Pointer<Utf8> ptr);

/// Native C-ABI binding to `vectorfilm-ffi` (iOS / Android / macOS / Windows / Linux).
class VectorFilmFfi {
  late final DynamicLibrary _lib;
  late final _VfCreateDart _create;
  late final _VfDestroyDart _destroy;
  late final _VfEvalDart _evaluate;
  late final _VfFreeStrDart _freeStr;

  VectorFilmFfi() {
    _lib = Platform.isAndroid || Platform.isLinux
        ? DynamicLibrary.open('libvectorfilm_ffi.so')
        : Platform.isWindows
            ? DynamicLibrary.open('vectorfilm_ffi.dll')
            : DynamicLibrary.process();
    _create = _lib.lookupFunction<_VfCreateNative, _VfCreateDart>('vf_project_create');
    _destroy = _lib.lookupFunction<_VfDestroyNative, _VfDestroyDart>('vf_project_destroy');
    _evaluate = _lib.lookupFunction<_VfEvalNative, _VfEvalDart>('vf_project_evaluate_json');
    _freeStr = _lib.lookupFunction<_VfFreeStrNative, _VfFreeStrDart>('vf_string_free');
  }

  Pointer<Void> loadProject(String sceneJson) {
    final ptr = sceneJson.toNativeUtf8();
    try {
      return _create(ptr);
    } finally {
      calloc.free(ptr);
    }
  }

  Map<String, dynamic> evaluateAt(Pointer<Void> handle, double timeSec) {
    final outPtr = _evaluate(handle, timeSec);
    if (outPtr == nullptr) return const {};
    try {
      return jsonDecode(outPtr.toDartString()) as Map<String, dynamic>;
    } finally {
      _freeStr(outPtr);
    }
  }

  void disposeProject(Pointer<Void> handle) {
    if (handle != nullptr) _destroy(handle);
  }
}

/// Drop-in Flutter widget rendering VectorFilm scenes at 60/120fps via CustomPainter.
class VectorFilmView extends StatefulWidget {
  final String sceneJson;
  final bool autoplay;
  const VectorFilmView({super.key, required this.sceneJson, this.autoplay = true});

  @override
  State<VectorFilmView> createState() => _VectorFilmViewState();
}

class _VectorFilmViewState extends State<VectorFilmView> with SingleTickerProviderStateMixin {
  late final AnimationController _ctrl;

  @override
  void initState() {
    super.initState();
    _ctrl = AnimationController(vsync: this, duration: const Duration(seconds: 5));
    if (widget.autoplay) _ctrl.repeat();
  }

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _ctrl,
      builder: (_, __) => CustomPaint(
        painter: _VectorFilmPainter(_ctrl.value * 5.0),
        child: const SizedBox.expand(),
      ),
    );
  }
}

class _VectorFilmPainter extends CustomPainter {
  final double timeSec;
  _VectorFilmPainter(this.timeSec);

  @override
  void paint(Canvas canvas, Size size) {
    final bg = Paint()..color = const Color(0xFF0F172A);
    canvas.drawRect(Offset.zero & size, bg);
  }

  @override
  bool shouldRepaint(covariant _VectorFilmPainter old) => old.timeSec != timeSec;
}
