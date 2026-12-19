extends Node2D
class_name VectorFilmPlayer

## Path to a `.json` or `.vf` VectorFilm scene resource.
@export_file("*.json", "*.vf") var scene_path: String = ""
@export var autoplay: bool = true
@export var loop: bool = true

var _project: Dictionary = {}
var _time: float = 0.0
var _playing: bool = false

func _ready() -> void:
	if scene_path != "":
		load_scene(scene_path)
	if autoplay:
		play()

func load_scene(path: String) -> void:
	var file := FileAccess.open(path, FileAccess.READ)
	if file == null:
		push_error("VectorFilmPlayer: failed to open %s" % path)
		return
	var parsed = JSON.parse_string(file.get_as_text())
	if typeof(parsed) == TYPE_DICTIONARY:
		_project = parsed
		_time = 0.0
		queue_redraw()

func play() -> void:
	_playing = true

func pause() -> void:
	_playing = false

func seek(sec: float) -> void:
	_time = max(0.0, sec)
	queue_redraw()

func _process(delta: float) -> void:
	if not _playing:
		return
	var dur: float = float(_project.get("duration", 5.0))
	_time += delta
	if _time > dur:
		_time = fmod(_time, dur) if loop else dur
	queue_redraw()

func _draw() -> void:
	var canvas_cfg: Dictionary = _project.get("canvas", {})
	var w: float = float(canvas_cfg.get("width", 640.0))
	var h: float = float(canvas_cfg.get("height", 360.0))
	draw_rect(Rect2(Vector2.ZERO, Vector2(w, h)), Color(0.06, 0.09, 0.16, 1.0))
