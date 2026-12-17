import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons

ColumnLayout {
  id: root
  property var bluetooth: ({})
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  PlainText {
    text: root.strings ? root.strings.t("bt.devices") : "Connected Devices"
    font.bold: true
    font.pixelSize: Style.font.subtitle
  }

  PlainText {
    visible: (root.bluetooth.devices || []).length === 0
    text: root.strings ? root.strings.t("bt.empty") : "No connected Bluetooth devices"
    color: root.muted
    font.pixelSize: Style.font.body
  }

  Repeater {
    model: root.bluetooth.devices || []
    delegate: Rectangle {
      required property var modelData
      Layout.fillWidth: true
      implicitHeight: btCol.implicitHeight + Style.space(10)
      radius: Math.min(6, Style.cornerRadius)
      color: root.panelBg

      ColumnLayout {
        id: btCol
        anchors.fill: parent
        anchors.margins: Style.space(5)
        spacing: Style.space(4)

        RowLayout {
          Layout.fillWidth: true
          PlainText {
            text: String(modelData.name || "Bluetooth Device")
            font.bold: true
            font.pixelSize: Style.font.bodySmall
            Layout.fillWidth: true
          }
          PlainText {
            text: modelData.battery_pct !== null && modelData.battery_pct !== undefined
                  ? (String(modelData.battery_pct) + "%")
                  : "Connected"
            color: Commons.Color.accent
            font.bold: true
            font.pixelSize: Style.font.bodySmall
          }
        }

        MetricBar {
          visible: modelData.battery_pct !== null && modelData.battery_pct !== undefined
          Layout.fillWidth: true
          value: Number(modelData.battery_pct || 0)
        }
      }
    }
  }
}
