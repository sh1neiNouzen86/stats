import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import "Format.js" as Fmt

ColumnLayout {
  id: root
  property var gpu: ({})
  property var history: []
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    PlainText {
      text: String(root.gpu.name || (root.strings ? root.strings.t("tab.gpu") : "Apple AGX GPU"))
      font.bold: true
      font.pixelSize: Style.font.subtitle
      Layout.fillWidth: true
    }
    PlainText {
      text: root.gpu.available ? (Commons.I18n.formatNumber(Number(root.gpu.usage_pct || 0), 1) + "%") : "—"
      color: Number(root.gpu.usage_pct || 0) >= 85 ? Commons.Color.urgent : Commons.Color.accent
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
  }

  PlainText {
    visible: !root.gpu.available
    Layout.fillWidth: true
    wrapMode: Text.WordWrap
    color: root.muted
    text: root.strings ? root.strings.t("gpu.unavailable") : "Apple AGX GPU telemetry unavailable."
  }

  Sparkline {
    visible: !!root.gpu.available
    Layout.fillWidth: true
    values: root.history
    maxValue: 100
  }

  GridLayout {
    visible: !!root.gpu.available
    Layout.fillWidth: true
    columns: 2
    columnSpacing: Style.space(8)
    rowSpacing: Style.space(6)

    Repeater {
      model: [
        { k: root.strings ? root.strings.t("gpu.freq") : "Frequency", v: Fmt.formatFreq(root.gpu.freq_mhz) },
        { k: root.strings ? root.strings.t("gpu.power") : "Power", v: Commons.I18n.formatNumber(Number(root.gpu.power_w || 0), 2) + " W" },
        { k: root.strings ? root.strings.t("gpu.temp") : "Die Temp", v: root.gpu.temp_c !== null && root.gpu.temp_c !== undefined ? (Commons.I18n.formatNumber(Number(root.gpu.temp_c), 1) + " °C") : "—" },
        { k: root.strings ? root.strings.t("gpu.pstate") : "P-State", v: "P" + String(root.gpu.pstate || 0) + " · " + Math.round(Number(root.gpu.jobs_per_sec || 0)) + " jobs/s" }
      ]
      delegate: Rectangle {
        required property var modelData
        Layout.fillWidth: true
        implicitHeight: cellCol.implicitHeight + Style.space(10)
        radius: Math.min(6, Style.cornerRadius)
        color: root.panelBg

        ColumnLayout {
          id: cellCol
          anchors.fill: parent
          anchors.margins: Style.space(5)
          spacing: 2
          PlainText {
            text: modelData.k
            color: root.muted
            font.pixelSize: Style.font.bodySmall
          }
          PlainText {
            text: modelData.v
            font.bold: true
            font.pixelSize: Style.font.body
          }
        }
      }
    }
  }

  // Unified GPU Memory bar
  ColumnLayout {
    visible: !!root.gpu.available && Number(root.gpu.mem_limit_bytes || 0) > 0
    Layout.fillWidth: true
    spacing: Style.space(4)

    RowLayout {
      Layout.fillWidth: true
      PlainText {
        text: root.strings ? root.strings.t("gpu.vram") : "Unified GPU Memory"
        color: root.muted
        font.pixelSize: Style.font.bodySmall
        font.bold: true
      }
      Item { Layout.fillWidth: true }
      PlainText {
        text: Fmt.formatBytes(Number(root.gpu.mem_resident_bytes || 0) + Number(root.gpu.mem_kernel_bytes || 0))
              + " / " + Fmt.formatBytes(root.gpu.mem_limit_bytes)
        font.pixelSize: Style.font.bodySmall
      }
    }

    MetricBar {
      Layout.fillWidth: true
      value: Number(root.gpu.mem_used_pct || 0)
    }
  }

  // Top GPU clients via DRM fdinfo
  PlainText {
    visible: !!root.gpu.available && (root.gpu.top_processes || []).length > 0
    text: root.strings ? root.strings.t("gpu.processes") : "Top GPU Clients"
    color: root.muted
    font.pixelSize: Style.font.bodySmall
    font.bold: true
  }

  ColumnLayout {
    visible: !!root.gpu.available
    Layout.fillWidth: true
    spacing: Style.space(3)

    Repeater {
      model: (root.gpu.top_processes || []).slice(0, 5)
      delegate: RowLayout {
        required property var modelData
        Layout.fillWidth: true
        PlainText {
          Layout.fillWidth: true
          text: String(modelData.name || "")
          font.pixelSize: Style.font.bodySmall
        }
        PlainText {
          text: Fmt.formatBytes(modelData.resident_bytes)
          color: Commons.Color.accent
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }
}
