import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Window

import io.github.birdietx.ImageUpdater

ApplicationWindow {
    id: window
    title: updater.windowTitle
    width: 600
    height: 500
    minimumWidth: 400
    minimumHeight: 360
    visible: true

    Updater {
        id: updater
        onOutputLine: (line) => {
            output.insert(output.liveStart, line + "\n")
            output.liveStart += line.length + 1
        }
        onLiveTextChanged: {
            output.remove(output.liveStart, output.length)
            output.insert(output.liveStart, updater.liveText)
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 12

        Item { Layout.fillHeight: true }

        // Large icon. A flat button shows a theme icon without extra modules.
        ToolButton {
            Layout.alignment: Qt.AlignHCenter
            enabled: false
            background: null
            display: AbstractButton.IconOnly
            icon.source: updater.iconName
            icon.width: 96
            icon.height: 96
            icon.color: palette.windowText
        }

        Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            visible: text !== ""
            text: updater.statusTitle
            font.pointSize: Qt.application.font.pointSize * 1.8
            font.bold: true
            wrapMode: Text.Wrap
        }

        Label {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            visible: text !== ""
            text: updater.statusDescription
            wrapMode: Text.Wrap
            opacity: 0.8
        }

        ColumnLayout {
            Layout.alignment: Qt.AlignHCenter
            visible: updater.busy
            spacing: 4

            ProgressBar {
                Layout.preferredWidth: 300
                indeterminate: updater.progressIndeterminate
                value: updater.progressFraction
            }
            Label {
                Layout.alignment: Qt.AlignHCenter
                text: updater.progressText
                font.pointSize: Qt.application.font.pointSize * 0.9
            }
        }

        Button {
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Check for updates")
            enabled: !updater.busy
            onClicked: updater.check()
        }

        Button {
            Layout.alignment: Qt.AlignHCenter
            text: qsTr("Restart now")
            visible: updater.restartVisible
            highlighted: true
            onClicked: updater.restart()
        }

        Item { Layout.fillHeight: true }

        // Command output, in a section that is closed by default.
        ToolButton {
            id: detailsToggle
            checkable: true
            onToggled: output.cursorPosition = output.text.lastIndexOf("\n") + 1
            text: (checked ? "▾ " : "▸ ") + qsTr("Details")
        }

        ScrollView {
            Layout.fillWidth: true
            Layout.preferredHeight: 200
            visible: detailsToggle.checked

            TextArea {
                id: output
                property int liveStart: 0
                textFormat: TextEdit.PlainText
                readOnly: true
                wrapMode: TextEdit.NoWrap
                font.family: "monospace"
                selectByMouse: true
                onTextChanged: cursorPosition = text.lastIndexOf("\n") + 1
            }
        }
    }
}
