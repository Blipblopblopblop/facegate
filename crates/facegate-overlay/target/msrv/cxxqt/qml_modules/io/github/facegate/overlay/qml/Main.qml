// The overlay's two layer-shell windows. Neither takes focus or input, so they
// never get in the way of typing a password.
//
//  • scanHud: top-centre indicator while a face is being scanned.
//  • enrollPanel: centred progress panel while a face is enrolled from a
//    client without its own UI (`facegate enroll` in a terminal).
import QtQuick
import QtQuick.Effects
import QtQuick.Window
import org.kde.layershell 1.0 as LayerShell
import io.github.facegate.overlay

QtObject {
    id: root

    readonly property color panelColor: Qt.rgba(0.07, 0.07, 0.08, 0.86)
    readonly property color edgeColor: Qt.rgba(1, 1, 1, 0.09)
    readonly property color textColor: "white"
    readonly property color dimTextColor: Qt.rgba(1, 1, 1, 0.62)

    property OverlayBackend backend: OverlayBackend {
        Component.onCompleted: start()
    }

    // ── Face scan indicator ────────────────────────────────────────────
    property Window scanHud: Window {
        id: hud

        readonly property string mode: root.backend.auth_state
        readonly property bool active: mode !== ""

        width: 232
        height: 252
        color: "transparent"
        flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput | Qt.WindowDoesNotAcceptFocus
        visible: active || card.opacity > 0.01
        title: "Face Unlock"

        LayerShell.Window.scope: "facegate-scan"
        LayerShell.Window.layer: LayerShell.Window.LayerOverlay
        LayerShell.Window.anchors: LayerShell.Window.AnchorTop
        LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
        LayerShell.Window.exclusionZone: -1
        LayerShell.Window.activateOnShow: false

        onModeChanged: {
            if ((mode === "scanning" || mode === "face") && !card.shown) {
                glyph.reset();
                card.shown = true;
            }
            const linger = { success: 1000, failure: 1800, unavailable: 2200 }[mode];
            if (linger !== undefined) {
                hideTimer.serial = root.backend.auth_serial;
                hideTimer.interval = linger;
                hideTimer.restart();
            } else {
                hideTimer.stop();
            }
            if (mode === "")
                card.shown = false;
        }

        Timer {
            id: hideTimer
            property int serial: 0
            onTriggered: {
                card.shown = false;
                dismissTimer.serial = serial;
                dismissTimer.restart();
            }
        }
        // Let the fade-out finish before telling the backend.
        Timer {
            id: dismissTimer
            property int serial: 0
            interval: 260
            onTriggered: root.backend.dismiss_auth(serial)
        }

        Rectangle {
            id: card
            property bool shown: false

            width: 200
            height: 212
            anchors.horizontalCenter: parent.horizontalCenter
            y: 24
            radius: 36
            color: root.panelColor
            border.color: root.edgeColor
            border.width: 1

            opacity: shown ? 1 : 0
            scale: shown ? 1 : 0.86
            Behavior on opacity { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
            Behavior on scale { NumberAnimation { duration: 320; easing.type: Easing.OutBack } }

            FaceGlyph {
                id: glyph
                anchors.horizontalCenter: parent.horizontalCenter
                y: 20
                width: 124
                height: 124
                mode: hud.mode === "" ? "unavailable" : hud.mode
            }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: glyph.bottom
                anchors.topMargin: 14
                width: parent.width - 28
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                maximumLineCount: 2
                wrapMode: Text.WordWrap
                color: hud.mode === "success" ? glyph.successColor
                     : hud.mode === "failure" ? glyph.failureColor
                     : root.textColor
                font.pixelSize: 15
                font.weight: Font.DemiBold
                text: root.backend.auth_message
                Behavior on color { ColorAnimation { duration: 200 } }
            }
        }
    }

    // ── Enrolment panel ────────────────────────────────────────────────
    property Window enrollPanel: Window {
        id: panel

        readonly property string mode: root.backend.enroll_state
        readonly property bool finished: mode === "finished"

        width: 400
        height: 500
        color: "transparent"
        flags: Qt.FramelessWindowHint | Qt.WindowTransparentForInput | Qt.WindowDoesNotAcceptFocus
        visible: mode !== "" || sheet.opacity > 0.01
        title: "Face Unlock setup"

        // No anchors: the compositor centres the surface on the screen.
        LayerShell.Window.anchors: LayerShell.Window.AnchorNone
        LayerShell.Window.scope: "facegate-enroll"
        LayerShell.Window.layer: LayerShell.Window.LayerOverlay
        LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
        LayerShell.Window.exclusionZone: -1
        LayerShell.Window.activateOnShow: false

        onFinishedChanged: if (finished) closeTimer.restart()
        Timer {
            id: closeTimer
            interval: 3500
            onTriggered: root.backend.dismiss_enroll()
        }

        Rectangle {
            id: sheet
            anchors.fill: parent
            anchors.margins: 12
            radius: 32
            color: root.panelColor
            border.color: root.edgeColor
            border.width: 1
            opacity: panel.mode !== "" ? 1 : 0
            scale: panel.mode !== "" ? 1 : 0.92
            Behavior on opacity { NumberAnimation { duration: 240; easing.type: Easing.OutCubic } }
            Behavior on scale { NumberAnimation { duration: 320; easing.type: Easing.OutBack } }

            Text {
                id: heading
                anchors.horizontalCenter: parent.horizontalCenter
                y: 26
                color: root.textColor
                font.pixelSize: 21
                font.weight: Font.Bold
                text: panel.finished
                      ? (root.backend.enroll_ok ? "All set" : "Setup didn't finish")
                      : "Setting up Face Unlock"
            }

            Item {
                id: stage
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: heading.bottom
                anchors.topMargin: 22
                width: 236
                height: 236
                readonly property real inner: width - 34

                Rectangle {
                    anchors.centerIn: parent
                    width: stage.inner
                    height: width
                    radius: width / 2
                    color: Qt.rgba(1, 1, 1, 0.06)
                }

                Image {
                    id: camera
                    anchors.centerIn: parent
                    width: stage.inner
                    height: width
                    source: root.backend.preview
                    fillMode: Image.PreserveAspectCrop
                    smooth: true
                    cache: false
                    visible: false
                    layer.enabled: true
                }
                Rectangle {
                    id: mask
                    anchors.centerIn: parent
                    width: stage.inner
                    height: width
                    radius: width / 2
                    visible: false
                    layer.enabled: true
                    layer.smooth: true
                }
                MultiEffect {
                    anchors.fill: camera
                    source: camera
                    maskEnabled: true
                    maskSource: mask
                    maskThresholdMin: 0.5
                    maskSpreadAtMin: 1.0
                    opacity: panel.finished ? 0.2 : (root.backend.preview.length > 0 ? 1 : 0)
                    Behavior on opacity { NumberAnimation { duration: 200 } }
                }

                // Result: the same glyph as the scan indicator.
                FaceGlyph {
                    anchors.centerIn: parent
                    width: 150
                    height: 150
                    visible: panel.finished
                    mode: root.backend.enroll_ok ? "success" : "failure"
                }

                ProgressRing {
                    anchors.fill: parent
                    done: root.backend.enroll_done
                    needed: root.backend.enroll_needed
                    scanning: panel.mode === "running"
                    complete: panel.finished && root.backend.enroll_ok
                    fillColor: panel.finished && !root.backend.enroll_ok ? "#ff453a"
                             : complete ? "#30d158" : accentColor
                }
            }

            Text {
                id: hint
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: stage.bottom
                anchors.topMargin: 20
                width: parent.width - 48
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                maximumLineCount: 3
                elide: Text.ElideRight
                color: root.textColor
                font.pixelSize: 17
                font.weight: Font.DemiBold
                text: panel.finished ? root.backend.enroll_message : root.backend.enroll_hint
            }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.top: hint.bottom
                anchors.topMargin: 8
                width: parent.width - 48
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                color: root.dimTextColor
                font.pixelSize: 13
                text: panel.finished
                      ? (root.backend.enroll_ok ? "Look at the camera next time you unlock." : "Check the camera shutter and try again.")
                      : root.backend.enroll_done + " of " + root.backend.enroll_needed + " captured · Ctrl+C in the terminal cancels"
            }
        }
    }
}
