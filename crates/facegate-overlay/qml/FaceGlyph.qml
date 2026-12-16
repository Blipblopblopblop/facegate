// Face ID style glyph: four corner brackets around a simple face, inside a
// ring of ticks. States: "scanning" (no face yet: brackets breathe, a sweep
// runs around the ring), "face" (brackets close in, sweep speeds up),
// "success" (turns green, the face gives way to a check mark), "failure"
// (turns red and shakes) and "unavailable" (dims).
import QtQuick
import QtQuick.Shapes

Item {
    id: glyph

    property string mode: "scanning"
    property color baseColor: "white"
    property color successColor: "#30d158"
    property color failureColor: "#ff453a"

    readonly property bool busy: mode === "scanning" || mode === "face"
    readonly property color tint: mode === "success" ? successColor
                                : mode === "failure" ? failureColor
                                : mode === "unavailable" ? Qt.alpha(baseColor, 0.55)
                                : baseColor

    implicitWidth: 120
    implicitHeight: 120

    // Restart from a clean pose (a new attempt reuses the glyph).
    function reset() {
        shake.stop();
        art.x = 0;
    }

    onModeChanged: {
        if (mode === "failure")
            shake.restart();
        if (busy)
            reset();
    }

    // ── Ring of ticks with a travelling highlight ───────────────────────
    Item {
        id: ring
        anchors.fill: parent
        readonly property int count: 48
        property real phase: 0

        NumberAnimation on phase {
            from: 0; to: ring.count
            duration: glyph.mode === "face" ? 700 : 1300
            loops: Animation.Infinite
            running: glyph.busy && glyph.visible
        }

        Repeater {
            model: ring.count
            delegate: Rectangle {
                required property int index
                // Distance behind the moving head of the sweep, 0 … count.
                readonly property real lag: (ring.phase - index + ring.count) % ring.count
                width: 2.5
                height: glyph.width * 0.075
                radius: width / 2
                x: glyph.width / 2 - width / 2
                y: 0
                antialiasing: true
                color: glyph.tint
                opacity: glyph.mode === "success" ? 1
                       : !glyph.busy ? 0.25
                       : 0.18 + 0.82 * Math.max(0, 1 - lag / (ring.count * 0.35))
                Behavior on opacity { enabled: !glyph.busy; NumberAnimation { duration: 250 } }
                Behavior on color { ColorAnimation { duration: 250 } }
                transform: Rotation {
                    origin.x: 1.25
                    origin.y: glyph.height / 2
                    angle: index * 360 / ring.count
                }
            }
        }
    }

    // ── Brackets, face and check mark, drawn on a 100 × 100 grid ────────
    Item {
        id: art
        width: glyph.width * 0.56
        height: width
        y: (glyph.height - height) / 2
        // `x` is offset by the shake animation around this centre.
        readonly property real centreX: (glyph.width - width) / 2
        transform: Translate { x: art.centreX }

        readonly property real unit: width / 100
        readonly property real stroke: 6.5

        scale: glyph.mode === "face" ? 0.88 : glyph.mode === "success" ? 0.95 : 1.0
        Behavior on scale { NumberAnimation { duration: 260; easing.type: Easing.OutBack } }

        SequentialAnimation on opacity {
            running: glyph.mode === "scanning" && glyph.visible
            loops: Animation.Infinite
            alwaysRunToEnd: true
            NumberAnimation { to: 0.55; duration: 650; easing.type: Easing.InOutSine }
            NumberAnimation { to: 1.0; duration: 650; easing.type: Easing.InOutSine }
        }

        component Stroke: ShapePath {
            strokeWidth: art.stroke
            strokeColor: glyph.tint
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
        }

        Shape {
            id: brackets
            width: 100; height: 100
            scale: art.unit
            transformOrigin: Item.TopLeft
            preferredRendererType: Shape.CurveRenderer
            Stroke { PathSvg { path: "M 4 28 L 4 20 Q 4 4 20 4 L 28 4" } }
            Stroke { PathSvg { path: "M 72 4 L 80 4 Q 96 4 96 20 L 96 28" } }
            Stroke { PathSvg { path: "M 96 72 L 96 80 Q 96 96 80 96 L 72 96" } }
            Stroke { PathSvg { path: "M 28 96 L 20 96 Q 4 96 4 80 L 4 72" } }
        }

        Shape {
            id: face
            width: 100; height: 100
            scale: art.unit
            transformOrigin: Item.TopLeft
            preferredRendererType: Shape.CurveRenderer
            opacity: glyph.mode === "success" ? 0 : 1
            Behavior on opacity { NumberAnimation { duration: 160 } }
            Stroke { PathSvg { path: "M 32 34 L 32 42" } }
            Stroke { PathSvg { path: "M 68 34 L 68 42" } }
            Stroke { PathSvg { path: "M 50 34 L 50 56 L 45 56" } }
            Stroke {
                // Smile, flat while unavailable, down when not recognised.
                PathSvg {
                    path: glyph.mode === "failure" ? "M 36 74 Q 50 64 64 74"
                        : glyph.mode === "unavailable" ? "M 37 70 L 63 70"
                        : "M 35 67 Q 50 79 65 67"
                }
            }
        }

        // Check mark, popping in on success.
        Item {
            width: art.width
            height: art.height
            readonly property bool on: glyph.mode === "success"
            opacity: on ? 1 : 0
            scale: on ? 1 : 0.5
            Behavior on opacity { NumberAnimation { duration: 180 } }
            Behavior on scale { NumberAnimation { duration: 340; easing.type: Easing.OutBack; easing.overshoot: 2.2 } }
            Shape {
                width: 100; height: 100
                scale: art.unit
                transformOrigin: Item.TopLeft
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeWidth: art.stroke * 1.3
                    strokeColor: glyph.successColor
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    PathSvg { path: "M 28 52 L 44 67 L 73 35" }
                }
            }
        }
    }

    SequentialAnimation {
        id: shake
        loops: 1
        NumberAnimation { target: art; property: "x"; to: -12; duration: 55; easing.type: Easing.OutQuad }
        NumberAnimation { target: art; property: "x"; to: 11; duration: 85; easing.type: Easing.InOutQuad }
        NumberAnimation { target: art; property: "x"; to: -8; duration: 80; easing.type: Easing.InOutQuad }
        NumberAnimation { target: art; property: "x"; to: 5; duration: 70; easing.type: Easing.InOutQuad }
        NumberAnimation { target: art; property: "x"; to: 0; duration: 60; easing.type: Easing.OutQuad }
    }
}
