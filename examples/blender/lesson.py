"""One disposable Blender process. Manual practice with explicit one-step assistance."""
import json
import os
from pathlib import Path
import subprocess
import uuid
import sys
import time

import bmesh
import bpy

HERE = Path(__file__).resolve().parent
LOG_DIR = HERE
ARGS = sys.argv[sys.argv.index("--") + 1:]
STATIC = "--static" in ARGS
GUIDE = json.loads((HERE / "guide.json").read_text(encoding="utf8"))
ACTIONS = ("plane", "edit", "extrude", "finish")
if [(s["id"], s["condition"]) for s in GUIDE["steps"]] != [(a, "column."+a) for a in ACTIONS]:
    raise ValueError("Guide does not match the Blender adapter")


STATES = ("empty", "plane", "edit", "raised", "object")
ENGINE = HERE.parents[1] / "target/debug/guidekit.exe"


def validate_response(result, state, previous):
    # The adapter accepts only an engine decision consistent with the observed geometry.
    if not isinstance(result, dict):
        raise ValueError("invalid engine response")
    if result.get("status") == "completed":
        if state != "object" or result != dict(status="completed", step_id=None, event="completed"):
            raise ValueError("unexpected completion")
        return 4
    index = ACTIONS.index(result.get("step_id"))
    event = "advanced" if index > previous else "recovery" if index < previous else "unchanged"
    if (state != STATES[index] or result.get("status") != "active"
            or result.get("instruction") != GUIDE["steps"][index]["instruction"]
            or result.get("event") != event):
        raise ValueError("inconsistent engine response")
    return index


def evaluate(state, previous):
    facts = {
        "column.plane": state != "empty",
        "column.edit": state in ("edit", "raised", "object"),
        "column.extrude": state in ("raised", "object"),
        "column.finish": state == "object",
    }
    request = dict(guide=GUIDE, facts=facts, previous_step=ACTIONS[previous])
    result = subprocess.run(
        [str(ENGINE), "evaluate"],
        input=json.dumps(request).encode(), capture_output=True, check=True,
        timeout=3, creationflags=subprocess.CREATE_NO_WINDOW)
    response = json.loads(result.stdout)
    return validate_response(response, state, previous), response


FIX = {
    "engine": "引导服务响应异常。已暂停帮助，正在重试。",
    "skipped": "按 Tab 切回上一模式，等警示消失后再按 Tab。",
    "replaced": "对象或网格已换。请撤销替换，或移除练习物体后重建平面。",
    "wrong": "添加的不是网格。Ctrl+Z 撤销，再添加平面。",
    "position": "平面偏移或尺寸不对。Ctrl+Z 撤销，Shift+C 归中游标。",
    "exit": "还没有挤出就退出了。按 Tab 回到编辑模式。",
    "lost": "练习物体已移除。Ctrl+Z 恢复或重新添加平面。",
    "extra": "只保留一个平面。Ctrl+Z 撤销多余操作。",
    "active": "请选中练习网格，回到对象或编辑模式。",
    "shape": "网格结构不对。Ctrl+Z 撤销，再从默认平面开始。",
    "select": "按 A 全选平面，再挤出。",
    "height": "方向或高度不对。确认后 Ctrl+Z，再按 E → Z → 2 → 回车。",
    "early": "请撤销到平面，进入编辑模式并全选，等警示消失后再挤出。",
}


def static_warning(problem):
    if problem in ("skipped", "early", "replaced", "engine"):
        return FIX[problem]
    return None


def mesh_identity(obj):
    return obj.session_uid, obj.data.session_uid


def inspect_scene(scene, obj):
    if not scene.objects:
        return "empty"
    if len(scene.objects) != 1:
        return "extra"
    if scene.objects[0].type != "MESH":
        return "wrong"
    if obj is None or obj != scene.objects[0] or not obj.select_get() or obj.mode not in {"EDIT", "OBJECT"}:
        return "active"
    edit = obj.mode == "EDIT"
    mesh = bmesh.from_edit_mesh(obj.data) if edit else obj.data
    verts = mesh.verts if edit else mesh.vertices
    faces = mesh.faces if edit else mesh.polygons
    if len(verts) not in (4, 8) or len(faces) not in (1, 6):
        return "shape"
    points = [tuple(round(v, 4) for v in obj.matrix_world @ vert.co) for vert in verts]
    base = {(x, y, 0) for x in (-1, 1) for y in (-1, 1)}
    if len(points) == 4 and set(points) != base:
        return "position"
    if len(points) == 4 and set(points) == base and len(faces) == 1 and len(mesh.edges) == 4:
        if edit and (not all(v.select for v in verts) or not all(f.select for f in faces)):
            return "select"
        return "edit" if edit else "plane"
    top = {(x, y, 2) for x, y, _ in base}
    if len(points) != 8 or not base.issubset(points):
        return "shape"
    if set(points) != base | top:
        return "height"
    expected = {frozenset(top), frozenset(base)}
    for axis in (0, 1):
        for side in (-1, 1):
            expected.add(frozenset(p for p in base | top if p[axis] == side))
    actual = set()
    for face in faces:
        if edit:
            actual.add(frozenset(tuple(round(n, 4) for n in obj.matrix_world @ v.co)
                                 for v in face.verts))
        else:
            actual.add(frozenset(points[i] for i in face.vertices))
    if actual != expected or len(mesh.edges) != 12:
        return "shape"
    return "raised" if edit else "object"


class Lesson:
    def __init__(self):
        self.start = time.monotonic()
        self.errors = 0
        self.step = 0
        self.problem = None
        self.summary = ""
        self.assists = 0
        self.changed = self.start
        self.enabled = True
        self.scene_id = bpy.context.scene.session_uid
        self.plane_key = None
        self.instruction = ""
        self.last = None
        self.retry_at = 0
        self.update(bpy.context)

    def decide(self, state):
        try:
            return evaluate(state, self.step)
        except (OSError, subprocess.SubprocessError, ValueError):
            self.last = None
            self.problem = "engine"
            self.changed = time.monotonic()
            self.retry_at = self.changed + 2
            if hasattr(self, "voice"):
                self.voice.stop("引导服务异常，语音请求已取消。")
            return None

    def update(self, context):
        if self.step == 4 or time.monotonic() < self.retry_at:
            return
        state = read_state(context)
        # Check identity before deduplicating samples with identical geometry.
        key = None
        if state in STATES and state != "empty":
            key = mesh_identity(context.view_layer.objects.active)
            if self.plane_key is not None and key != self.plane_key:
                state = "replaced"
        if state == self.last:
            return
        self.last = state
        step = None
        recovery = False
        if state in ("raised", "object") and self.step < 2:
            state = "early"
        if state in STATES:
            decision = self.decide(state)
            if decision is None:
                return
            step, result = decision
            if step > self.step + 1:
                step, state = None, "skipped"
            else:
                self.instruction = result.get("instruction", "")
                recovery = result["event"] == "recovery"
                if step in (0, 1):
                    self.plane_key = key
        elif state not in FIX:
            state = "shape"
        if recovery and step in (0, 1):
            self.problem = "lost" if not step else "exit"
            self.errors += 1
            self.step = step
            self.changed = time.monotonic()
            return
        if step == self.step and self.problem in ("lost", "exit"):
            return
        if step != self.step or self.problem:
            if step is not None or state != self.problem:
                self.changed = time.monotonic()
        if step is None:
            if state != self.problem:
                self.errors += 1
            self.problem = state
            return
        self.step, self.problem = step, None
        if step == 4:
            seconds = round(time.monotonic() - self.start, 2)
            self.summary = f"{seconds} 秒    ·    纠错 {self.errors} 次"
            row = dict(seconds=seconds, errors=self.errors, guided=not STATIC,
                       blender=bpy.app.version_string, task="closed-column-v2", assists=self.assists)
            try:
                with (LOG_DIR / "blender-runs.jsonl").open("a", encoding="utf8") as log:
                    print(json.dumps(row), file=log)
            except OSError:
                self.summary += "    记录未保存"


def read_state(context):
    return inspect_scene(context.scene, context.view_layer.objects.active)


def transforming(context):
    return any(op.bl_idname.startswith(("TRANSFORM_OT_", "MESH_OT_extrude"))
               for op in getattr(context.window, "modal_operators", ()))


def eligible(context, lesson):
    if lesson.problem == "engine" or time.monotonic() < lesson.retry_at:
        return False
    if not lesson.enabled or lesson.summary or bpy.data.filepath or len(bpy.data.scenes) != 1:
        return False
    scene = context.scene
    if scene.session_uid != lesson.scene_id or scene.unit_settings.scale_length != 1:
        return False
    if context.window and getattr(context.window, "modal_operators", ()):
        return False
    state = read_state(context)
    if state != STATES[lesson.step]:
        return False
    if state == "empty":
        return not bpy.data.objects and (context.collection or context.scene.collection).is_editable
    obj = context.view_layer.objects.active
    return (mesh_identity(obj) == lesson.plane_key and obj.is_editable and obj.data.is_editable
            and obj.data.users == 1 and not obj.modifiers and not obj.constraints
            and not obj.parent and not obj.data.shape_keys and not obj.animation_data
            and not obj.data.animation_data and not obj.hide_get() and obj.matrix_world.is_identity
            and not obj.data.materials and not obj.vertex_groups and not obj.keys()
            and not obj.data.keys() and not obj.hide_select)


VOICE_SCRIPT = HERE / "voice.ps1"


class VoiceRequest:
    """Single-use intent. The child owns speech input, never Blender state."""
    def __init__(self, lesson):
        self.lesson = lesson
        self.child = None
        self.message = ""
        self.until = 0
        self.cooldown = 0
        self.dispatch_deadline = None

    def token(self, context):
        obj = context.view_layer.objects.active
        return (context.scene.session_uid, self.lesson.step, self.lesson.changed,
                self.lesson.assists, read_state(context), obj.session_uid if obj else None,
                obj.data.session_uid if obj and obj.type == "MESH" else None)

    def start(self, context, mode="Listen"):
        if self.child or time.monotonic() < self.cooldown:
            return False
        if not eligible(context, self.lesson):
            return False
        if mode == "Listen" and bpy.app.background:
            return False
        self.bound = self.token(context)
        self.marker = Path(os.environ["DCC_BUDDY_SESSION"]) / (uuid.uuid4().hex + ".ready")
        shell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
        self.deadline = time.monotonic() + 10
        self.child = subprocess.Popen(
            [str(shell), "-NoProfile", "-NonInteractive", "-File", str(VOICE_SCRIPT),
             "-Mode", mode, "-ReadyPath", str(self.marker)],
            creationflags=subprocess.CREATE_NO_WINDOW, stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        return True

    def status(self):
        if self.child:
            if self.marker.exists():
                return "正在听，请说「你来帮我做」。再点「停止收音」取消。"
            return "正在启动本地识别，请稍候…"
        return self.message if time.monotonic() < self.until else ""

    def stop(self, message="已取消收音，继续手动练习。"):
        child, self.child = self.child, None
        if child:
            if child.poll() is None:
                child.kill()
            child.communicate()
            self.marker.unlink(missing_ok=True)
        self.cooldown = time.monotonic() + 1
        self.message, self.until = message, time.monotonic() + 4

    def poll(self, context):
        if not self.child:
            return
        if time.monotonic() >= self.deadline:
            return self.stop("语音超时，本次未操作。")
        if (not context.scene or not self.lesson.enabled or self.token(context) != self.bound
                or transforming(context)):
            return self.stop("练习状态已改变，语音请求已取消。")
        if self.child.poll() is None:
            return
        lines = self.child.stdout.read().splitlines()
        if self.child.returncode:
            return self.stop("语音不可用，请检查中文语音组件和麦克风权限。")
        if lines != [b"READY", b"HELP"]:
            return self.stop("没有听清指定口令，未操作。请点语音重试。")
        self.stop("当前步骤无法安全执行，请手动继续。")
        self.dispatch_deadline = self.deadline
        try:
            done = eligible(context, self.lesson) and bpy.ops.dcc_buddy.help_step() == {"FINISHED"}
        finally:
            self.dispatch_deadline = None
        if done and self.lesson.problem != "engine":
            self.message = "收到「你来帮我做」，已完成一步。接下来由你操作。"


def register_voice(lesson):
    voice = lesson.voice

    class BuddyVoice(bpy.types.Operator):
        bl_idname = "dcc_buddy.voice_once"
        bl_label = "小C · 语音帮忙"
        bl_description = "点击后仅本地收音一次，说「你来帮我做」。再次点击取消"
        bl_options = {"INTERNAL"}

        def execute(self, context):
            if voice.child:
                voice.stop()
            else:
                try:
                    if not voice.start(context):
                        self.report({"WARNING"}, "请稍候，结束变换并恢复到当前练习步骤。")
                        return {"CANCELLED"}
                except OSError:
                    self.report({"WARNING"}, "无法启动本地中文识别。")
                    return {"CANCELLED"}
            return {"FINISHED"}

    bpy.utils.register_class(BuddyVoice)


def test_voice(context, lesson):
    voice = lesson.voice
    icons = bpy.types.UILayout.bl_rna.functions["operator"].parameters["icon"].enum_items
    assert "SOUND" in icons
    assert voice.start(context, "Test")
    voice.child.kill()
    voice.child.wait(timeout=5)
    voice.poll(context)
    assert not voice.child and not lesson.assists and "不可用" in voice.message
    voice.cooldown = 0
    assert voice.start(context, "Test")
    voice.stop()
    voice.poll(context)
    assert not voice.child and not lesson.assists and not voice.start(context, "Test")
    print("OK cancellation and cooldown")
    for mode in ("Negative", "Test"):
        voice.cooldown = 0
        assert voice.start(context, mode)
        assert not voice.start(context, mode)
        voice.child.wait(timeout=12)
        voice.poll(context)
        voice.poll(context)
        assert lesson.assists == int(mode == "Test"), voice.message
        print("OK offline", mode, voice.message)
    voice.cooldown = 0
    assert voice.start(context, "Test")
    voice.deadline = 0
    voice.poll(context)
    assert not voice.child and "超时" in voice.message
    voice.cooldown = 0
    assert voice.start(context, "Test")
    bpy.ops.object.mode_set(mode="EDIT")
    voice.child.wait(timeout=12)
    voice.poll(context)
    assert not voice.child and lesson.assists == 1 and "改变" in voice.message
    bpy.ops.object.mode_set(mode="OBJECT")
    print("OK timeout, duplicate and stale speech rejected")



def register_help(lesson):
    lesson.voice = VoiceRequest(lesson)
    register_voice(lesson)
    class BuddyStep(bpy.types.Operator):
        bl_idname = "dcc_buddy.help_step"
        bl_label = "小C · 帮我做这一步"
        bl_description = "只执行当前练习一步，然后交还给你。Ctrl+Z 可撤销"
        bl_options = {"UNDO"}

        def execute(self, context):
            if not eligible(context, lesson):
                self.report({"WARNING"}, "未操作。请结束变换，按提示恢复唯一的默认练习网格。")
                return {"CANCELLED"}
            if lesson.voice.child:
                lesson.voice.stop("已切换到手动帮助，语音已取消。")
            decision = lesson.decide(read_state(context))
            if decision is None or decision[0] != lesson.step:
                self.report({"WARNING"}, "引导服务无法确认当前步骤，本次未操作。")
                return {"CANCELLED"}
            deadline = lesson.voice.dispatch_deadline
            if deadline and time.monotonic() >= deadline:
                return {"CANCELLED"}
            step, _ = decision
            if step == 0:
                result = bpy.ops.mesh.primitive_plane_add(size=2, enter_editmode=False,
                                                         align="WORLD", location=(0, 0, 0))
            elif step == 2:
                result = bpy.ops.mesh.extrude_region_move(
                    TRANSFORM_OT_translate={"value": (0, 0, 2), "orient_type": "GLOBAL"})
            else:
                result = bpy.ops.object.mode_set(mode="EDIT" if step == 1 else "OBJECT")
            if "FINISHED" not in result:
                self.report({"WARNING"}, "当前步骤无法执行，请手动操作。")
                return {"CANCELLED"}
            context.view_layer.update()
            lesson.assists += 1
            lesson.update(context)
            self.report({"INFO"}, "已执行一步，接下来由你操作。Ctrl+Z 可撤销。")
            return {"FINISHED"}

    bpy.utils.register_class(BuddyStep)

    def header(self, context):
        if lesson.enabled and not lesson.summary and context.scene.session_uid == lesson.scene_id:
            row = self.layout.row(align=True)
            row.operator("dcc_buddy.voice_once",
                         text="停止收音" if lesson.voice.child else "语音帮忙",
                         icon="CANCEL" if lesson.voice.child else "SOUND")
            row.operator(BuddyStep.bl_idname, icon="PLAY")
            row.label(text=f"{lesson.step+1}/4")

    bpy.types.VIEW3D_HT_header.prepend(header)

    def disable(_):
        lesson.voice.stop()
        lesson.enabled = False

    bpy.app.handlers.load_pre.append(disable)
    bpy.app.handlers.save_pre.append(disable)


def verify_engine_guard(lesson):
    global ENGINE
    for invalid in (None, {}, {"status": "completed", "step_id": None, "event": "completed"},
                    {"status": "active", "step_id": "edit", "event": "advanced",
                     "instruction": GUIDE["steps"][1]["instruction"]}):
        try:
            validate_response(invalid, "empty", 0)
        except ValueError:
            continue
        raise AssertionError("accepted stale response")
    bpy.ops.mesh.primitive_plane_add()
    bpy.ops.object.mode_set(mode="EDIT")
    lesson.update(bpy.context)
    assert lesson.step == 0 and lesson.problem == "skipped"
    bpy.ops.object.mode_set(mode="OBJECT")
    bpy.ops.object.delete()
    lesson.update(bpy.context)
    original = ENGINE
    try:
        ENGINE = LOG_DIR / "missing.exe"
        assert bpy.ops.dcc_buddy.help_step() == {"CANCELLED"}
        assert lesson.problem == "engine" and not bpy.context.scene.objects
    finally:
        ENGINE = original
    lesson.retry_at = 0
    lesson.update(bpy.context)
    assert not lesson.problem and lesson.step == 0 and not lesson.assists
    from unittest.mock import patch
    for failure in (subprocess.CalledProcessError(1, "guidekit"),
                    subprocess.TimeoutExpired("guidekit", 3)):
        bpy.ops.mesh.primitive_plane_add()
        with patch.object(subprocess, "run", side_effect=failure):
            lesson.update(bpy.context)
            assert lesson.problem == "engine" and not lesson.summary
            assert bpy.ops.dcc_buddy.help_step() == {"CANCELLED"}
        bpy.ops.object.delete()
        lesson.retry_at = 0
        lesson.update(bpy.context)
        assert not lesson.assists and not bpy.context.scene.objects
    lesson.errors = 0
    lesson.voice.cooldown = 0
    print("OK mismatched response, skipped step, unavailable engine and retry")


def verify_observations():
    context = bpy.context
    lesson = Lesson()

    def observe(expected, step, problem=None):
        context.view_layer.update()
        assert read_state(context) == expected
        lesson.update(context)
        assert (lesson.step, lesson.problem) == (step, problem), (lesson.step, lesson.problem)
        assert bool(lesson.summary) == (step == 4)
        if problem in ("replaced", "skipped", "early"):
            assert not eligible(context, lesson)
            assert static_warning(lesson.problem) == FIX[problem]

    bpy.ops.mesh.primitive_plane_add()
    bpy.ops.object.mode_set(mode="EDIT")
    observe("edit", 0, "skipped")
    bpy.ops.object.mode_set(mode="OBJECT")
    observe("plane", 1)
    original = context.active_object
    mesh = original.data
    original.data = mesh.copy()
    observe("plane", 1, "replaced")
    original.data = mesh
    observe("plane", 1)
    bpy.ops.object.mode_set(mode="EDIT")
    observe("edit", 2)

    # Swap objects between samples, keeping the mesh and mode identical.
    bpy.ops.object.mode_set(mode="OBJECT")
    replacement = original.copy()
    collection = context.collection
    collection.objects.unlink(original)
    collection.objects.link(replacement)
    context.view_layer.objects.active = replacement
    replacement.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    observe("edit", 2, "replaced")
    bpy.ops.object.mode_set(mode="OBJECT")
    replacement.data = mesh.copy()
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.extrude_region_move(TRANSFORM_OT_translate={"value": (0, 0, 2)})
    observe("raised", 2, "replaced")
    bpy.ops.object.mode_set(mode="OBJECT")
    observe("object", 2, "replaced")
    bpy.data.objects.remove(replacement, do_unlink=True)
    collection.objects.link(original)
    context.view_layer.objects.active = original
    original.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    observe("edit", 2)

    # A complete column is not enough when extrusion was never observed in edit mode.
    bpy.ops.mesh.extrude_region_move(TRANSFORM_OT_translate={"value": (0, 0, 2)})
    bpy.ops.object.mode_set(mode="OBJECT")
    observe("object", 2, "skipped")
    observe("object", 2, "skipped")
    bpy.ops.object.mode_set(mode="EDIT")
    observe("raised", 3)
    assert not static_warning(lesson.problem)
    bpy.ops.object.mode_set(mode="OBJECT")
    original.data = mesh.copy()
    observe("object", 3, "replaced")
    original.data = mesh
    observe("object", 4)
    bpy.ops.object.delete()
    print("OK object and mesh replacement refused, missed samples recovered in static mode")

    lesson = Lesson()
    bpy.ops.mesh.primitive_plane_add()
    observe("plane", 1)
    bpy.ops.object.delete()
    observe("empty", 0, "lost")
    bpy.ops.mesh.primitive_plane_add()
    observe("plane", 1)
    assert eligible(context, lesson)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.extrude_region_move(TRANSFORM_OT_translate={"value": (0, 0, 2)})
    observe("raised", 1, "early")
    bpy.ops.object.mode_set(mode="OBJECT")
    observe("object", 1, "early")
    bpy.ops.object.delete()
    print("OK new plane accepted after reset, missing plane edit rejected")


def verify():
    assert bpy.app.background
    verify_observations()
    lesson = Lesson()

    def expect(state):
        bpy.context.view_layer.update()
        actual = inspect_scene(bpy.context.scene, bpy.context.active_object)
        assert actual == state, (actual, state)
        lesson.update(bpy.context)
        print("OK", actual, flush=True)

    expect("empty")
    bpy.ops.mesh.primitive_plane_add()
    expect("plane")
    bpy.ops.object.mode_set(mode="EDIT")
    expect("edit")
    bpy.ops.mesh.select_all(action="DESELECT")
    expect("select")
    bpy.ops.mesh.select_all(action="SELECT")
    expect("edit")
    bpy.ops.mesh.extrude_region_move(TRANSFORM_OT_translate={"value": (0, 0, 1)})
    expect("height")
    bpy.ops.transform.translate(value=(0, 0, 1))
    expect("raised")
    bpy.ops.object.mode_set(mode="OBJECT")
    expect("object")
    assert lesson.step == 4 and lesson.errors == 2
    bpy.ops.object.delete()
    practice = Lesson()
    register_help(practice)
    verify_engine_guard(practice)
    for i, state in enumerate(("plane", "edit", "raised", "object")):
        if i == 0 and "--verify-voice" in ARGS:
            test_voice(bpy.context, practice)
        else:
            assert bpy.ops.dcc_buddy.help_step() == {"FINISHED"}
        assert read_state(bpy.context) == state and practice.assists == i+1
        if i == 0:
            obj = bpy.context.active_object
            mod = obj.modifiers.new("Keep", "BEVEL")
            assert bpy.ops.dcc_buddy.help_step() == {"CANCELLED"}
            assert len(obj.modifiers) == 1
            obj.modifiers.remove(mod)
            other = bpy.data.objects.new("Other", None)
            bpy.context.scene.collection.objects.link(other)
            assert read_state(bpy.context) == "extra"
            assert bpy.ops.dcc_buddy.help_step() == {"CANCELLED"}
            assert len(bpy.context.scene.objects) == 2
            bpy.data.objects.remove(other, do_unlink=True)
            obj.location.x = 3
            bpy.context.view_layer.update()
            assert read_state(bpy.context) == "position"
            assert bpy.ops.dcc_buddy.help_step() == {"CANCELLED"}
            assert obj.location.x == 3 and practice.assists == 1
            obj.location.x = 0
            bpy.context.view_layer.update()
        if i == 1:
            bpy.ops.object.mode_set(mode="OBJECT")
            practice.update(bpy.context)
            practice.update(bpy.context)
            assert practice.problem == "exit" and practice.errors == 1
            bpy.ops.object.mode_set(mode="EDIT")
            practice.update(bpy.context)
    assert practice.summary
    print("OK one-step assistance, refusal, premature exit and recovery")


def install():
    import blf
    import gpu
    from gpu_extras.batch import batch_for_shader

    bpy.context.preferences.view.show_splash = False
    font = blf.load(str(Path(os.environ["WINDIR"]) / "Fonts/msyh.ttc"))
    lesson = Lesson()
    if not STATIC:
        register_help(lesson)

    def draw():
        if not lesson.enabled or bpy.context.scene.session_uid != lesson.scene_id:
            return
        scale = bpy.context.preferences.system.ui_scale
        width = min(640, bpy.context.region.width / scale - 32)
        shader = gpu.shader.from_builtin("UNIFORM_COLOR")
        coords = [(x * scale, y * scale) for x, y in
                  ((16, 36), (width, 36), (width, 124), (16, 124))]
        batch = batch_for_shader(shader, "TRIS", {"pos": coords}, indices=((0,1,2),(0,2,3)))
        shader.bind()
        shader.uniform_float("color", (20/255, 35/255, 56/255, 1))
        batch.draw(shader)
        title = "DCC Buddy    /    小C    ·    2 m 方柱"
        hint = "Shift+A → Mesh → Plane    /    Tab → A → E → Z → 2 → Enter → Tab"
        warning = static_warning(lesson.problem) if STATIC else lesson.problem
        if lesson.summary:
            title, hint = "完成！闭合的 2 m 方柱已就绪。", lesson.summary
        elif STATIC and warning:
            title, hint = "DCC Buddy    /    请先恢复练习状态", warning
        elif not STATIC:
            title = f"小C   {lesson.step+1}/4    ·    顶部「帮我做这一步」"
            if time.monotonic() - lesson.changed >= 12:
                title = "卡住了？点视图顶部「帮我做这一步」，完成后交还给你。"
            if lesson.problem:
                title = "小C   请先修正    ·    修正后继续手动练习"
            hint = FIX.get(lesson.problem, lesson.instruction)
            if lesson.voice.status():
                title = lesson.voice.status()
        accent = (255,195,115) if warning else (87,212,243)
        for y, line, color in [(89, title, accent), (57, hint, (241,247,252))]:
            blf.size(font, 16*scale)
            blf.position(font, 32*scale, y*scale, 0)
            blf.color(font, *(v/255 for v in color), 1)
            blf.draw(font, line)

    def poll():
        context = bpy.context
        if not lesson.enabled:
            return None
        if not STATIC and lesson.voice.child:
            if not context.screen or not context.view_layer:
                lesson.voice.stop()
            else:
                lesson.voice.poll(context)
        if not context.screen or not context.scene or context.scene.session_uid != lesson.scene_id:
            return 0.15
        if not transforming(context):
            lesson.update(context)
        for area in context.screen.areas:
            if area.type == "VIEW_3D":
                area.tag_redraw()
        return None if lesson.summary else 0.15

    bpy.types.SpaceView3D.draw_handler_add(draw, (), "WINDOW", "POST_PIXEL")
    bpy.app.timers.register(poll, first_interval=0.2)
    print("DCC Buddy lesson registered", os.getpid(), flush=True)


if not os.getenv("DCC_BUDDY_SESSION") or bpy.data.filepath or "--factory-startup" not in sys.argv:
    raise RuntimeError("Use start.cmd in a fresh factory session")
for item in list(bpy.context.scene.objects):
    bpy.data.objects.remove(item, do_unlink=True)
bpy.context.scene.unit_settings.system = "METRIC"
if bpy.app.background and "--verify" in ARGS:
    LOG_DIR = Path(os.environ["DCC_BUDDY_SESSION"])
    verify()
elif not bpy.app.background:
    install()
