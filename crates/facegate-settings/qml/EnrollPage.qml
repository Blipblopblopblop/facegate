// Guided enrolment: circular live preview, progress ring, hints, result.
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Effects
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import io.github.facegate

Kirigami.Page {
    id: page

    required property FaceUnlockBackend backend
    signal closed()

    title: "Set Up Face Unlock"
    globalToolBarStyle: Kirigami.ApplicationHeaderStyle.None

    readonly property bool finished: backend.finished && !backend.enrolling
    readonly property bool waitingForPassword: backend.enrolling && backend.preview.length === 0

    property bool cancelRequested: false

    Connections {
        target: page.backend
        function onFinishedChanged() {
            if (page.backend.finished && page.cancelRequested) {
                page.cancelRequested = false;
                page.backend.acknowledge();
                page.closed();
            }
        }
    }

    function close() {
        if (backend.enrolling) {
            cancelRequested = true;
            backend.cancel_enroll();
        } else {
            backend.acknowledge();
            page.closed();
        }
    }

    Keys.onEscapePressed: close()

    ColumnLayout {
        anchors.centerIn: parent
        width: Math.min(parent.width - Kirigami.Units.gridUnit * 2, Kirigami.Units.gridUnit * 24)
        spacing: Kirigami.Units.largeSpacing * 2

        Kirigami.Heading {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            level: 1
            text: page.finished
                  ? (backend.enroll_ok ? "All set" : "Setup didn't finish")
                  : "Set Up Face Unlock"
        }

        // ── Camera circle ─────────────────────────────────────────
        Item {
            id: stage
            Layout.alignment: Qt.AlignHCenter
            implicitWidth: Kirigami.Units.gridUnit * 15
            implicitHeight: implicitWidth

            readonly property real inner: width - Kirigami.Units.gridUnit * 2.2

            Rectangle {
                anchors.centerIn: parent
                width: stage.inner
                height: width
                radius: width / 2
                color: Qt.darker(Kirigami.Theme.backgroundColor, 1.35)
            }

            Image {
                id: camera
                anchors.centerIn: parent
                width: stage.inner
                height: width
                source: backend.preview
                fillMode: Image.PreserveAspectCrop
                smooth: true
                cache: false
                asynchronous: false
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
                opacity: page.finished ? 0.25 : (backend.preview.length > 0 ? 1 : 0)
                Behavior on opacity { NumberAnimation { duration: Kirigami.Units.longDuration } }
            }

            // Waiting for the password dialog / camera.
            Kirigami.Icon {
                anchors.centerIn: parent
                width: Kirigami.Units.iconSizes.huge
                height: width
                visible: page.waitingForPassword
                source: "dialog-password"
                color: Kirigami.Theme.disabledTextColor
                isMask: true
            }

            // Result badge.
            Rectangle {
                anchors.centerIn: parent
                width: Kirigami.Units.iconSizes.enormous
                height: width
                radius: width / 2
                color: backend.enroll_ok ? Kirigami.Theme.positiveBackgroundColor : Kirigami.Theme.negativeBackgroundColor
                visible: page.finished
                scale: visible ? 1 : 0.4
                Behavior on scale { NumberAnimation { duration: Kirigami.Units.veryLongDuration; easing.type: Easing.OutBack } }
                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: parent.width * 0.6
                    height: width
                    source: backend.enroll_ok ? "checkmark" : "dialog-close"
                    color: backend.enroll_ok ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.negativeTextColor
                    isMask: true
                }
            }

            ProgressRing {
                anchors.fill: parent
                done: page.finished && backend.enroll_ok ? needed : backend.enroll_done
                needed: backend.enroll_needed
                scanning: backend.enrolling
                complete: page.finished && backend.enroll_ok
                fillColor: page.finished && !backend.enroll_ok ? Kirigami.Theme.negativeTextColor
                         : complete ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.highlightColor
            }
        }

        // ── Guidance ──────────────────────────────────────────────
        QQC2.Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            font.pointSize: Kirigami.Theme.defaultFont.pointSize * 1.35
            text: page.finished ? backend.enroll_message : backend.enroll_hint
            Behavior on text {
                SequentialAnimation {
                    NumberAnimation { target: parent; property: "opacity"; to: 0.3; duration: 80 }
                    PropertyAction {}
                    NumberAnimation { target: parent; property: "opacity"; to: 1; duration: 160 }
                }
            }
        }

        QQC2.Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            color: Kirigami.Theme.disabledTextColor
            text: page.finished
                  ? (backend.enroll_ok
                     ? "Lock your screen with Meta+L, then look at the camera and press Enter."
                     : "Check that the camera shutter is open and your face is well inside the circle.")
                  : page.waitingForPassword
                    ? "Face Unlock asks for your password so that nobody else can add their face to your account."
                    : backend.enroll_done + " of " + backend.enroll_needed + " captured"
        }

        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            spacing: Kirigami.Units.largeSpacing

            QQC2.Button {
                visible: page.finished && !backend.enroll_ok
                icon.name: "view-refresh"
                text: "Try Again"
                onClicked: backend.start_enroll()
            }
            QQC2.Button {
                text: page.finished ? "Done" : "Cancel"
                icon.name: page.finished ? "dialog-ok-apply" : "dialog-cancel"
                highlighted: page.finished
                onClicked: page.close()
            }
        }
    }
}
