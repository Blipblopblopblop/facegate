// Face Unlock: main window.
import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import io.github.facegate

Kirigami.ApplicationWindow {
    id: root

    title: "Face Unlock"
    width: Kirigami.Units.gridUnit * 30
    height: Kirigami.Units.gridUnit * 38
    minimumWidth: Kirigami.Units.gridUnit * 22
    minimumHeight: Kirigami.Units.gridUnit * 28

    readonly property var faces: JSON.parse(faceBackend.faces_json)
    readonly property var services: JSON.parse(faceBackend.services_json)
    readonly property bool setUp: faces.length > 0

    FaceUnlockBackend {
        id: faceBackend
        Component.onCompleted: refresh()
        // Content height changes once data arrives; start at the top.
        onLoadedChanged: scrollTop.restart()
    }

    // `facegate-settings --screenshot <file.png>`: render, save the window, quit (docs and visual tests).
    readonly property string screenshotPath: {
        const a = Qt.application.arguments;
        const i = a.indexOf("--screenshot");
        return i >= 0 && i + 1 < a.length ? a[i + 1] : "";
    }
    // `--show-enroll`: open the enrolment page without starting a capture (layout checks).
    Component.onCompleted: if (Qt.application.arguments.indexOf("--show-enroll") >= 0) pageStack.layers.push(enrollPage)

    Timer {
        running: root.screenshotPath.length > 0 && faceBackend.loaded
        interval: 1500
        onTriggered: {
            const ok = root.pageStack.layers.grabToImage(result => {
                if (!result.saveToFile(root.screenshotPath))
                    console.warn("cannot save screenshot to", root.screenshotPath);
                Qt.quit();
            });
            if (!ok) {
                console.warn("screenshot: grabToImage failed");
                Qt.quit();
            }
        }
    }

    Timer {
        id: scrollTop
        interval: 120
        onTriggered: homePage.flickable.contentY = homePage.flickable.originY - homePage.flickable.topMargin
    }

    pageStack.initialPage: homePage
    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None

    function startEnroll() {
        faceBackend.start_enroll();
        pageStack.layers.push(enrollPage);
    }

    Component {
        id: enrollPage
        EnrollPage {
            backend: faceBackend
            onClosed: root.pageStack.layers.pop()
        }
    }

    Kirigami.PromptDialog {
        id: removeAllDialog
        title: "Remove all faces?"
        subtitle: "Face Unlock will stop working until you set it up again. Your password keeps working."
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: "Remove All"
                icon.name: "edit-delete-remove"
                onTriggered: { faceBackend.remove_face(-1); removeAllDialog.close(); }
            },
            Kirigami.Action {
                text: "Cancel"
                icon.name: "dialog-cancel"
                onTriggered: removeAllDialog.close()
            }
        ]
    }

    FormCard.FormCardPage {
        id: homePage
        title: "Face Unlock"

        // ── Header ────────────────────────────────────────────────
        ColumnLayout {
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.gridUnit * 2
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.largeSpacing

            Rectangle {
                Layout.alignment: Qt.AlignHCenter
                implicitWidth: Kirigami.Units.iconSizes.enormous * 1.25
                implicitHeight: implicitWidth
                radius: width / 2
                color: Qt.alpha(Kirigami.Theme.highlightColor, 0.12)
                border.width: 2
                border.color: Qt.alpha(Kirigami.Theme.highlightColor, root.setUp ? 0.9 : 0.35)

                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: Kirigami.Units.iconSizes.huge
                    height: width
                    source: root.setUp ? "user-identity" : "camera-web"
                    color: Kirigami.Theme.highlightColor
                    isMask: true
                }
            }

            Kirigami.Heading {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                level: 1
                text: "Face Unlock"
            }

            QQC2.Label {
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.gridUnit * 2
                Layout.rightMargin: Kirigami.Units.gridUnit * 2
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                color: Kirigami.Theme.disabledTextColor
                text: root.setUp
                      ? "Look at the camera to unlock your computer. Your password always works too."
                      : "Unlock your computer by looking at the camera — no password needed."
            }

            QQC2.Button {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: Kirigami.Units.smallSpacing
                visible: faceBackend.loaded && !root.setUp
                enabled: faceBackend.service_ok
                icon.name: "camera-web"
                text: "Set Up Face Unlock…"
                highlighted: true
                onClicked: root.startEnroll()
            }
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 30
            Layout.alignment: Qt.AlignHCenter
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            visible: faceBackend.loaded && !faceBackend.service_ok
            type: Kirigami.MessageType.Error
            text: faceBackend.status_text + " Start it with: sudo systemctl enable --now facegated"
        }

        // ── Your face ─────────────────────────────────────────────
        FormCard.FormHeader {
            visible: root.setUp
            title: "Your face"
        }

        FormCard.FormCard {
            visible: root.setUp

            Repeater {
                model: root.faces
                delegate: FormCard.AbstractFormDelegate {
                    required property var modelData
                    Layout.fillWidth: true
                    background: null
                    contentItem: RowLayout {
                        spacing: Kirigami.Units.largeSpacing
                        Kirigami.Icon {
                            source: "user-identity"
                            implicitWidth: Kirigami.Units.iconSizes.medium
                            implicitHeight: implicitWidth
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            QQC2.Label {
                                Layout.fillWidth: true
                                text: modelData.label.charAt(0).toUpperCase() + modelData.label.slice(1)
                                elide: Text.ElideRight
                            }
                            QQC2.Label {
                                Layout.fillWidth: true
                                text: "Added " + new Date(modelData.created * 1000).toLocaleDateString(Qt.locale(), "d MMMM yyyy")
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                            }
                        }
                        QQC2.ToolButton {
                            icon.name: "edit-delete"
                            text: "Remove"
                            display: QQC2.AbstractButton.IconOnly
                            QQC2.ToolTip.text: text
                            QQC2.ToolTip.visible: hovered
                            onClicked: faceBackend.remove_face(modelData.id)
                        }
                    }
                }
            }

            FormCard.FormDelegateSeparator {}

            FormCard.FormButtonDelegate {
                icon.name: "list-add"
                text: "Add an Alternative Appearance"
                description: "Glasses, a hat, or a different hairstyle"
                enabled: faceBackend.service_ok
                onClicked: root.startEnroll()
            }

            FormCard.FormDelegateSeparator {}

            FormCard.FormButtonDelegate {
                icon.name: "edit-delete-remove"
                text: "Remove All Faces"
                onClicked: removeAllDialog.open()
            }
        }

        // ── Try it ────────────────────────────────────────────────
        FormCard.FormHeader {
            visible: root.setUp
            title: "Try it"
        }

        FormCard.FormCard {
            visible: root.setUp

            FormCard.FormButtonDelegate {
                icon.name: faceBackend.testing ? "view-visible" : "media-playback-start"
                text: faceBackend.testing ? "Looking for you…" : "Test Face Unlock"
                description: "Look at the camera after clicking"
                enabled: !faceBackend.testing && faceBackend.service_ok
                onClicked: faceBackend.start_test()
                trailing: QQC2.BusyIndicator {
                    running: faceBackend.testing
                    visible: running
                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                    implicitHeight: implicitWidth
                }
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: faceBackend.test_message.length > 0
                type: faceBackend.test_ok ? Kirigami.MessageType.Positive : Kirigami.MessageType.Warning
                icon.name: faceBackend.test_ok ? "checkmark" : "dialog-warning"
                text: faceBackend.test_message
            }
        }

        // ── Where to use it ───────────────────────────────────────
        FormCard.FormHeader {
            title: "Use Face Unlock for"
        }

        FormCard.FormCard {
            Repeater {
                model: root.services
                delegate: FormCard.FormSwitchDelegate {
                    required property var modelData
                    required property int index
                    text: modelData.name
                    description: modelData.description
                    checked: modelData.enabled
                    enabled: !faceBackend.pam_busy
                    onToggled: faceBackend.set_service(modelData.id, checked)
                }
            }

            FormCard.FormTextDelegate {
                visible: faceBackend.pam_error.length > 0
                icon.name: "dialog-error"
                text: "Could not change this setting"
                description: faceBackend.pam_error
            }

            FormCard.FormDelegateSeparator {}

            FormCard.FormTextDelegate {
                icon.name: "help-hint"
                text: "How to use"
                description: "On the lock or login screen, look at the camera and press Enter with an empty password field."
                textItem.wrapMode: Text.WordWrap
            }
        }

        // ── Privacy & security ────────────────────────────────────
        FormCard.FormHeader {
            title: "Privacy and security"
        }

        FormCard.FormCard {
            Layout.bottomMargin: Kirigami.Units.gridUnit * 2

            FormCard.FormTextDelegate {
                icon.name: "security-high"
                text: "Stays on this computer"
                description: "Your face is stored as numbers, not photos, readable only by the system. Nothing is sent over the network."
            }

            FormCard.FormDelegateSeparator {}

            FormCard.FormTextDelegate {
                icon.name: "camera-web"
                text: "Checks for a real face"
                description: "The camera's infrared light must light up your face, so photos on a screen and videos are rejected."
            }

            FormCard.FormDelegateSeparator {}

            FormCard.FormTextDelegate {
                icon.name: "dialog-warning"
                text: "Convenience, not maximum security"
                description: "Face Unlock is weaker than a strong password, and a printed photo might still be accepted. Don't use it where that matters."
            }

            FormCard.FormDelegateSeparator {}

            FormCard.FormTextDelegate {
                text: faceBackend.service_ok ? faceBackend.status_text : "Facegate"
                description: "Face Unlock settings " + Qt.application.version
                textItem.color: Kirigami.Theme.disabledTextColor
            }
        }
    }
}
