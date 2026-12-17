import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons

ColumnLayout {
  id: root
  property var clock: ({})
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    ColumnLayout {
      Layout.fillWidth: true
      spacing: 2
      PlainText {
        text: String(root.clock.local_time || "--:--:--")
        color: Commons.Color.accent
        font.bold: true
        font.pixelSize: Style.font.subtitle + 6
      }
      PlainText {
        text: String(root.clock.local_date || "") + (root.clock.iso_week ? (" · W" + root.clock.iso_week) : "")
        color: root.muted
        font.pixelSize: Style.font.bodySmall
      }
    }
    PlainText {
      text: String(root.clock.local_zone || "Local")
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
  }

  PlainText {
    text: root.strings ? root.strings.t("clock.world") : "World Clocks"
    color: root.muted
    font.bold: true
    font.pixelSize: Style.font.bodySmall
  }

  ColumnLayout {
    Layout.fillWidth: true
    spacing: Style.space(5)

    Repeater {
      model: root.clock.zones || []
      delegate: Rectangle {
        required property var modelData
        Layout.fillWidth: true
        implicitHeight: zRow.implicitHeight + Style.space(10)
        radius: Math.min(6, Style.cornerRadius)
        color: root.panelBg

        RowLayout {
          id: zRow
          anchors.fill: parent
          anchors.margins: Style.space(5)
          spacing: Style.space(6)

          ColumnLayout {
            Layout.fillWidth: true
            spacing: 1
            PlainText {
              text: String(modelData.name || "")
              font.bold: true
              font.pixelSize: Style.font.bodySmall
            }
            PlainText {
              text: String(modelData.offset || "") + " · " + String(modelData.date || "")
              color: root.muted
              font.pixelSize: Style.font.bodySmall
            }
          }

          PlainText {
            text: String(modelData.time || "")
                  + (Number(modelData.day_delta || 0) > 0 ? " +1d"
                     : Number(modelData.day_delta || 0) < 0 ? " -1d" : "")
            color: Commons.Color.accent
            font.bold: true
            font.pixelSize: Style.font.body
          }
        }
      }
    }
  }
}
