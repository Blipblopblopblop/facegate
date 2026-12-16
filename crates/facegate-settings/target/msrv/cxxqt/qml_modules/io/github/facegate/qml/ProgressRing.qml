// Segmented progress ring drawn around the camera preview: one arc per
// captured sample, filled segments animate in, plus a spinning "scanning"
// arc while waiting.
import QtQuick
import QtQuick.Shapes
import org.kde.kirigami as Kirigami

Item {
    id: ring

    property int done: 0
    property int needed: 8
    property bool scanning: true
    property bool complete: false
    property real thickness: Kirigami.Units.gridUnit * 0.4
    property color trackColor: Qt.alpha(Kirigami.Theme.textColor, 0.15)
    property color fillColor: complete ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.highlightColor

    readonly property real radius: Math.min(width, height) / 2 - thickness

    Repeater {
        model: ring.needed
        delegate: Shape {
            id: seg
            required property int index
            readonly property real gap: 4
            readonly property real span: 360 / ring.needed
            readonly property bool filled: index < ring.done
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer

            ShapePath {
                strokeWidth: ring.thickness
                strokeColor: seg.filled ? ring.fillColor : ring.trackColor
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap
                Behavior on strokeColor { ColorAnimation { duration: Kirigami.Units.longDuration } }
                PathAngleArc {
                    centerX: ring.width / 2
                    centerY: ring.height / 2
                    radiusX: ring.radius
                    radiusY: ring.radius
                    startAngle: -90 + seg.index * seg.span + seg.gap
                    sweepAngle: seg.span - seg.gap * 2
                }
            }

            scale: filled ? 1.0 : 0.985
            Behavior on scale { NumberAnimation { duration: Kirigami.Units.longDuration; easing.type: Easing.OutBack } }
        }
    }

    // Scanning sweep just inside the ring.
    Shape {
        anchors.fill: parent
        visible: ring.scanning && !ring.complete
        preferredRendererType: Shape.CurveRenderer
        RotationAnimator on rotation {
            from: 0; to: 360
            duration: 1600
            loops: Animation.Infinite
            running: ring.scanning && !ring.complete
        }
        ShapePath {
            strokeWidth: ring.thickness * 0.35
            strokeColor: Qt.alpha(Kirigami.Theme.highlightColor, 0.7)
            fillColor: "transparent"
            capStyle: ShapePath.RoundCap
            PathAngleArc {
                centerX: ring.width / 2
                centerY: ring.height / 2
                radiusX: ring.radius - ring.thickness * 1.6
                radiusY: ring.radius - ring.thickness * 1.6
                startAngle: 0
                sweepAngle: 70
            }
        }
    }
}
