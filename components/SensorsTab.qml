import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons

ColumnLayout {
  id: root
  property var sensors: ({})
  property var powerHistory: []
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    PlainText {
      text: root.strings ? root.strings.t("tab.sensors") : "Apple SMC Sensors"
      font.bold: true
      font.pixelSize: Style.font.subtitle
      Layout.fillWidth: true
    }
    PlainText {
      visible: root.sensors.total_power_w !== null && root.sensors.total_power_w !== undefined
      text: Commons.I18n.formatNumber(Number(root.sensors.total_power_w || 0), 1) + " W"
      color: Commons.Color.accent
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
  }

  Sparkline {
    visible: root.powerHistory.length > 1
    Layout.fillWidth: true
    values: root.powerHistory
    autoScale: true
  }

  // Fans
  ColumnLayout {
    Layout.fillWidth: true
    spacing: Style.space(4)

    PlainText {
      text: root.strings ? root.strings.t("sensors.fans") : "Fans"
      color: root.muted
      font.bold: true
      font.pixelSize: Style.font.bodySmall
    }

    PlainText {
      visible: (root.sensors.fans || []).length === 0
      text: root.strings ? root.strings.t("sensors.fanless") : "No fans reported"
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }

    Repeater {
      model: root.sensors.fans || []
      delegate: ColumnLayout {
        required property var modelData
        Layout.fillWidth: true
        spacing: Style.space(3)
        RowLayout {
          Layout.fillWidth: true
          PlainText {
            text: String(modelData.name || "Fan")
            font.pixelSize: Style.font.bodySmall
            Layout.fillWidth: true
          }
          PlainText {
            text: String(modelData.rpm || 0) + " / " + String(modelData.max_rpm || 0) + " RPM"
            color: Commons.Color.accent
            font.bold: true
            font.pixelSize: Style.font.bodySmall
          }
        }
        MetricBar {
          Layout.fillWidth: true
          value: Number(modelData.pct || 0)
        }
      }
    }
  }

  // Power rails
  ColumnLayout {
    visible: (root.sensors.powers || []).length > 0
    Layout.fillWidth: true
    spacing: Style.space(3)

    PlainText {
      text: root.strings ? root.strings.t("sensors.powers") : "Power Rails"
      color: root.muted
      font.bold: true
      font.pixelSize: Style.font.bodySmall
    }

    Repeater {
      model: root.sensors.powers || []
      delegate: RowLayout {
        required property var modelData
        Layout.fillWidth: true
        PlainText {
          text: String(modelData.name || "")
          font.pixelSize: Style.font.bodySmall
          Layout.fillWidth: true
        }
        PlainText {
          text: Commons.I18n.formatNumber(Number(modelData.value || 0), 2) + " " + String(modelData.unit || "W")
          color: Commons.Color.accent
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }

  // Temperatures
  ColumnLayout {
    visible: (root.sensors.temperatures || []).length > 0
    Layout.fillWidth: true
    spacing: Style.space(3)

    PlainText {
      text: root.strings ? root.strings.t("sensors.temps") : "Temperatures"
      color: root.muted
      font.bold: true
      font.pixelSize: Style.font.bodySmall
    }

    Repeater {
      model: root.sensors.temperatures || []
      delegate: RowLayout {
        required property var modelData
        Layout.fillWidth: true
        PlainText {
          text: String(modelData.name || "")
          font.pixelSize: Style.font.bodySmall
          Layout.fillWidth: true
        }
        PlainText {
          text: Commons.I18n.formatNumber(Number(modelData.value || 0), 1) + " °C"
          color: Number(modelData.value || 0) >= 80 ? Commons.Color.urgent : Commons.Color.popups.text
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }
}
