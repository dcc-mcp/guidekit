window.GUIDEKIT_FRAMES = {
  "surface": {
    "id": "display.primary",
    "clip": {
      "x": 0,
      "y": 0,
      "width": 1280,
      "height": 720
    },
    "scale": 1,
    "theme": "dark",
    "obstacles": [
      {
        "x": 340,
        "y": 634,
        "width": 600,
        "height": 68
      }
    ]
  },
  "targets": {
    "export_menu": {
      "x": 24,
      "y": 14,
      "width": 84,
      "height": 28
    },
    "format_png": {
      "x": 470,
      "y": 300,
      "width": 150,
      "height": 40
    },
    "viewport_art": {
      "x": 40,
      "y": 96,
      "width": 360,
      "height": 460
    },
    "export_button": {
      "x": 1060,
      "y": 636,
      "width": 176,
      "height": 48
    }
  },
  "obstacles": [
    {
      "x": 340,
      "y": 634,
      "width": 600,
      "height": 68
    }
  ],
  "frames": [
    {
      "tool": "guidekit_mark_show",
      "caption": "Logarithmic Skydive cursor flight + glass rect on File",
      "hold": 2300,
      "call": {
        "marks": [
          {
            "kind": "rect",
            "id": "menu-box",
            "anchor": {
              "target_id": "export_menu"
            },
            "padding": 4,
            "radius": 8,
            "fill": "primary_fill",
            "stroke": "link"
          },
          {
            "kind": "pointer",
            "id": "agent",
            "anchor": {
              "target_id": "export_menu"
            },
            "treatment": "skydive",
            "speed_preset": "balanced",
            "trail": true,
            "smear": true,
            "label": "Inspecting File"
          }
        ]
      },
      "result": {
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_show",
        "is_error": false,
        "frame": {
          "protocol": "guidekit.agent-mark.v1",
          "operation": "show",
          "capture": "exclude",
          "version": 1,
          "status": "rendered",
          "guide_id": "skydive.export",
          "step_id": "step.1",
          "surface_id": "display.primary",
          "clip": {
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 720
          },
          "scale": 1,
          "input_passthrough": true,
          "generation": 1,
          "cancel_reason": null,
          "tokens": {
            "theme": "dark",
            "stroke": "#F3F4F6",
            "accent": "#60A5FA",
            "note_bg": "#111827",
            "note_fg": "#F3F4F6",
            "ghost_pointer": "#38BDF8",
            "heading_font": "\"Segoe Print\", \"Kaiti SC\", \"Hiragino Sans\", cursive, system-ui, sans-serif",
            "body_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif"
          },
          "items": [
            {
              "kind": "rect",
              "id": "menu-box",
              "bounds": {
                "x": 20,
                "y": 10,
                "width": 92,
                "height": 36
              },
              "radius": 8,
              "fill": "#FFFFFF33",
              "stroke": "#60CDFFFF",
              "stroke_width": 2,
              "opacity": 1
            },
            {
              "kind": "pointer",
              "id": "agent",
              "position": {
                "x": 66,
                "y": 28
              },
              "state": "hover",
              "button": null,
              "angle": 0,
              "label": "Inspecting File",
              "label_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "color": "#38BDF8",
              "motion": {
                "kind": "logarithmic",
                "preset": "balanced"
              },
              "settle_ms": null,
              "treatment": "skydive",
              "speed_preset": "balanced",
              "trail": true,
              "smear": true
            }
          ],
          "hidden_anchors": []
        },
        "report": {
          "requested": 2,
          "visible": 2,
          "marks": [
            {
              "id": "menu-box",
              "kind": "rect",
              "outcome": "visible"
            },
            {
              "id": "agent",
              "kind": "pointer",
              "outcome": "visible"
            }
          ],
          "summary": "2 of 2 marks visible.",
          "frame_id": "f1",
          "layout_metrics": {
            "horizontal_padding_min": 12,
            "horizontal_padding_max": 16,
            "vertical_padding_min": 6,
            "vertical_padding_max": 8,
            "obstacle_gap": 12,
            "default_stroke_width": 2
          }
        }
      }
    },
    {
      "tool": "guidekit_mark_show",
      "caption": "Critically-damped flight, press scale 0.91, TapBurst & progress arc",
      "hold": 2600,
      "call": {
        "marks": [
          {
            "kind": "rect",
            "id": "png-box",
            "anchor": {
              "target_id": "format_png"
            },
            "padding": 6,
            "radius": 10,
            "fill": "secondary_fill",
            "stroke": "green"
          },
          {
            "kind": "arc",
            "id": "png-arc",
            "anchor": {
              "target_id": "format_png"
            },
            "radius": 34,
            "start_degrees": -90,
            "end_degrees": 165,
            "width": 3.5,
            "color": "green"
          },
          {
            "kind": "ripple",
            "id": "tap",
            "anchor": {
              "target_id": "format_png"
            },
            "duration_ms": 400,
            "color": "link"
          },
          {
            "kind": "pointer",
            "id": "agent",
            "anchor": {
              "target_id": "format_png"
            },
            "state": "press",
            "button": "left",
            "treatment": "skydive",
            "speed_preset": "balanced",
            "trail": true,
            "smear": true,
            "label": "Select PNG"
          }
        ]
      },
      "result": {
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_show",
        "is_error": false,
        "frame": {
          "protocol": "guidekit.agent-mark.v1",
          "operation": "show",
          "capture": "exclude",
          "version": 1,
          "status": "rendered",
          "guide_id": "skydive.export",
          "step_id": "step.1",
          "surface_id": "display.primary",
          "clip": {
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 720
          },
          "scale": 1,
          "input_passthrough": true,
          "generation": 2,
          "cancel_reason": null,
          "tokens": {
            "theme": "dark",
            "stroke": "#F3F4F6",
            "accent": "#60A5FA",
            "note_bg": "#111827",
            "note_fg": "#F3F4F6",
            "ghost_pointer": "#38BDF8",
            "heading_font": "\"Segoe Print\", \"Kaiti SC\", \"Hiragino Sans\", cursive, system-ui, sans-serif",
            "body_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif"
          },
          "items": [
            {
              "kind": "rect",
              "id": "png-box",
              "bounds": {
                "x": 464,
                "y": 294,
                "width": 162,
                "height": 52
              },
              "radius": 10,
              "fill": "#FFFFFF29",
              "stroke": "#34C759FF",
              "stroke_width": 2,
              "opacity": 1
            },
            {
              "kind": "arc",
              "id": "png-arc",
              "center": {
                "x": 545,
                "y": 320
              },
              "radius": 34,
              "start_degrees": -90,
              "end_degrees": 165,
              "stroke_width": 3.5,
              "color": "#34C759FF",
              "opacity": 1,
              "cap": "round"
            },
            {
              "kind": "ripple",
              "id": "tap",
              "center": {
                "x": 545,
                "y": 320
              },
              "radius": 24,
              "duration_ms": 400,
              "animated": true,
              "color": "#60CDFFFF",
              "stroke_width": 2
            },
            {
              "kind": "pointer",
              "id": "agent",
              "position": {
                "x": 545,
                "y": 320
              },
              "state": "press",
              "button": "left",
              "angle": 0,
              "label": "Select PNG",
              "label_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "color": "#38BDF8",
              "motion": {
                "kind": "logarithmic",
                "preset": "balanced"
              },
              "settle_ms": null,
              "treatment": "skydive",
              "speed_preset": "balanced",
              "trail": true,
              "smear": true
            }
          ],
          "hidden_anchors": []
        },
        "report": {
          "requested": 4,
          "visible": 4,
          "marks": [
            {
              "id": "png-box",
              "kind": "rect",
              "outcome": "visible"
            },
            {
              "id": "png-arc",
              "kind": "arc",
              "outcome": "visible"
            },
            {
              "id": "tap",
              "kind": "ripple",
              "outcome": "visible"
            },
            {
              "id": "agent",
              "kind": "pointer",
              "outcome": "visible"
            }
          ],
          "summary": "4 of 4 marks visible.",
          "frame_id": "f2",
          "layout_metrics": {
            "horizontal_padding_min": 12,
            "horizontal_padding_max": 16,
            "vertical_padding_min": 6,
            "vertical_padding_max": 8,
            "obstacle_gap": 12,
            "default_stroke_width": 2
          }
        }
      }
    },
    {
      "tool": "guidekit_mark_patch",
      "caption": "Scene patch: physical RasterInkPen nib + lift-off taper & semantic typography",
      "hold": 3000,
      "call": {
        "remove": [
          "tap"
        ],
        "upsert": [
          {
            "kind": "brush",
            "id": "nib-ring",
            "points": [
              {
                "x": 112,
                "y": 158
              },
              {
                "x": 220,
                "y": 134
              },
              {
                "x": 332,
                "y": 166
              },
              {
                "x": 368,
                "y": 274
              },
              {
                "x": 348,
                "y": 408
              },
              {
                "x": 238,
                "y": 468
              },
              {
                "x": 118,
                "y": 444
              },
              {
                "x": 76,
                "y": 326
              },
              {
                "x": 104,
                "y": 196
              }
            ],
            "width": 11,
            "color": "orange",
            "width_model": "physical_nib",
            "seed": 42,
            "speed": 1150
          },
          {
            "kind": "line",
            "id": "guide-line",
            "from": {
              "x": 374,
              "y": 318
            },
            "to": {
              "x": 464,
              "y": 318
            },
            "color": "cyan",
            "dashed": true
          },
          {
            "kind": "text",
            "id": "art-label",
            "position": {
              "x": 86,
              "y": 486
            },
            "text": "Physical nib: speed/pressure + lift-off taper",
            "text_style": "callout",
            "emphasized": true,
            "color": "primary"
          }
        ]
      },
      "result": {
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_patch",
        "is_error": false,
        "frame": {
          "protocol": "guidekit.agent-mark.v1",
          "operation": "show",
          "capture": "exclude",
          "version": 1,
          "status": "rendered",
          "guide_id": "skydive.export",
          "step_id": "step.1",
          "surface_id": "display.primary",
          "clip": {
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 720
          },
          "scale": 1,
          "input_passthrough": true,
          "generation": 3,
          "cancel_reason": null,
          "tokens": {
            "theme": "dark",
            "stroke": "#F3F4F6",
            "accent": "#60A5FA",
            "note_bg": "#111827",
            "note_fg": "#F3F4F6",
            "ghost_pointer": "#38BDF8",
            "heading_font": "\"Segoe Print\", \"Kaiti SC\", \"Hiragino Sans\", cursive, system-ui, sans-serif",
            "body_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif"
          },
          "items": [
            {
              "kind": "rect",
              "id": "png-box",
              "bounds": {
                "x": 464,
                "y": 294,
                "width": 162,
                "height": 52
              },
              "radius": 10,
              "fill": "#FFFFFF29",
              "stroke": "#34C759FF",
              "stroke_width": 2,
              "opacity": 1
            },
            {
              "kind": "arc",
              "id": "png-arc",
              "center": {
                "x": 545,
                "y": 320
              },
              "radius": 34,
              "start_degrees": -90,
              "end_degrees": 165,
              "stroke_width": 3.5,
              "color": "#34C759FF",
              "opacity": 1,
              "cap": "round"
            },
            {
              "kind": "pointer",
              "id": "agent",
              "position": {
                "x": 545,
                "y": 320
              },
              "state": "press",
              "button": "left",
              "angle": 0,
              "label": "Select PNG",
              "label_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "color": "#38BDF8",
              "motion": {
                "kind": "logarithmic",
                "preset": "balanced"
              },
              "settle_ms": null,
              "treatment": "skydive",
              "speed_preset": "balanced",
              "trail": true,
              "smear": true
            },
            {
              "kind": "brush",
              "id": "nib-ring",
              "segments": [
                [
                  {
                    "x": 112,
                    "y": 158
                  },
                  {
                    "x": 220,
                    "y": 134
                  },
                  {
                    "x": 332,
                    "y": 166
                  },
                  {
                    "x": 368,
                    "y": 274
                  },
                  {
                    "x": 348,
                    "y": 408
                  },
                  {
                    "x": 238,
                    "y": 468
                  },
                  {
                    "x": 118,
                    "y": 444
                  },
                  {
                    "x": 76,
                    "y": 326
                  },
                  {
                    "x": 104,
                    "y": 196
                  }
                ]
              ],
              "stroke_width": 11,
              "stroke_color": "#FF9500FF",
              "opacity": 1,
              "cap": "round",
              "join": "round",
              "ink": [
                [
                  {
                    "x": 112,
                    "y": 158,
                    "w": 2.73,
                    "t": 0
                  },
                  {
                    "x": 113.07,
                    "y": 157.75,
                    "w": 2.89,
                    "t": 0.004
                  },
                  {
                    "x": 114.14,
                    "y": 157.51,
                    "w": 3.26,
                    "t": 0.008
                  },
                  {
                    "x": 115.22,
                    "y": 157.26,
                    "w": 3.81,
                    "t": 0.011
                  },
                  {
                    "x": 116.28,
                    "y": 157,
                    "w": 4.5,
                    "t": 0.014
                  },
                  {
                    "x": 117.35,
                    "y": 156.74,
                    "w": 5.29,
                    "t": 0.016
                  },
                  {
                    "x": 118.42,
                    "y": 156.48,
                    "w": 6.16,
                    "t": 0.019
                  },
                  {
                    "x": 119.49,
                    "y": 156.2,
                    "w": 7.04,
                    "t": 0.022
                  },
                  {
                    "x": 120.55,
                    "y": 155.93,
                    "w": 7.91,
                    "t": 0.024
                  },
                  {
                    "x": 121.62,
                    "y": 155.65,
                    "w": 8.73,
                    "t": 0.026
                  },
                  {
                    "x": 122.68,
                    "y": 155.37,
                    "w": 9.45,
                    "t": 0.029
                  },
                  {
                    "x": 123.74,
                    "y": 155.09,
                    "w": 10.03,
                    "t": 0.031
                  },
                  {
                    "x": 124.8,
                    "y": 154.8,
                    "w": 10.44,
                    "t": 0.033
                  },
                  {
                    "x": 125.87,
                    "y": 154.51,
                    "w": 10.62,
                    "t": 0.035
                  },
                  {
                    "x": 126.92,
                    "y": 154.21,
                    "w": 10.66,
                    "t": 0.037
                  },
                  {
                    "x": 127.98,
                    "y": 153.91,
                    "w": 10.71,
                    "t": 0.039
                  },
                  {
                    "x": 129.04,
                    "y": 153.61,
                    "w": 10.75,
                    "t": 0.041
                  },
                  {
                    "x": 130.1,
                    "y": 153.31,
                    "w": 10.81,
                    "t": 0.043
                  },
                  {
                    "x": 131.16,
                    "y": 153,
                    "w": 10.87,
                    "t": 0.045
                  },
                  {
                    "x": 132.21,
                    "y": 152.69,
                    "w": 10.94,
                    "t": 0.047
                  },
                  {
                    "x": 133.27,
                    "y": 152.38,
                    "w": 11.01,
                    "t": 0.049
                  },
                  {
                    "x": 134.32,
                    "y": 152.07,
                    "w": 11.08,
                    "t": 0.051
                  },
                  {
                    "x": 135.38,
                    "y": 151.76,
                    "w": 11.17,
                    "t": 0.052
                  },
                  {
                    "x": 136.43,
                    "y": 151.44,
                    "w": 11.25,
                    "t": 0.054
                  },
                  {
                    "x": 137.48,
                    "y": 151.12,
                    "w": 11.33,
                    "t": 0.056
                  },
                  {
                    "x": 138.53,
                    "y": 150.8,
                    "w": 11.41,
                    "t": 0.057
                  },
                  {
                    "x": 139.59,
                    "y": 150.48,
                    "w": 11.5,
                    "t": 0.059
                  },
                  {
                    "x": 140.64,
                    "y": 150.16,
                    "w": 11.57,
                    "t": 0.061
                  },
                  {
                    "x": 141.69,
                    "y": 149.83,
                    "w": 11.65,
                    "t": 0.062
                  },
                  {
                    "x": 142.74,
                    "y": 149.51,
                    "w": 11.72,
                    "t": 0.064
                  },
                  {
                    "x": 143.79,
                    "y": 149.19,
                    "w": 11.78,
                    "t": 0.065
                  },
                  {
                    "x": 144.84,
                    "y": 148.86,
                    "w": 11.84,
                    "t": 0.067
                  },
                  {
                    "x": 145.89,
                    "y": 148.53,
                    "w": 11.88,
                    "t": 0.068
                  },
                  {
                    "x": 146.94,
                    "y": 148.21,
                    "w": 11.92,
                    "t": 0.07
                  },
                  {
                    "x": 147.99,
                    "y": 147.88,
                    "w": 11.94,
                    "t": 0.071
                  },
                  {
                    "x": 149.04,
                    "y": 147.56,
                    "w": 11.96,
                    "t": 0.072
                  },
                  {
                    "x": 150.09,
                    "y": 147.23,
                    "w": 11.97,
                    "t": 0.074
                  },
                  {
                    "x": 151.15,
                    "y": 146.9,
                    "w": 11.97,
                    "t": 0.075
                  },
                  {
                    "x": 152.2,
                    "y": 146.58,
                    "w": 11.97,
                    "t": 0.077
                  },
                  {
                    "x": 153.25,
                    "y": 146.25,
                    "w": 11.97,
                    "t": 0.078
                  },
                  {
                    "x": 154.3,
                    "y": 145.93,
                    "w": 11.96,
                    "t": 0.079
                  },
                  {
                    "x": 155.35,
                    "y": 145.61,
                    "w": 11.95,
                    "t": 0.081
                  },
                  {
                    "x": 156.4,
                    "y": 145.29,
                    "w": 11.95,
                    "t": 0.082
                  },
                  {
                    "x": 157.45,
                    "y": 144.97,
                    "w": 11.95,
                    "t": 0.084
                  },
                  {
                    "x": 158.51,
                    "y": 144.64,
                    "w": 11.94,
                    "t": 0.085
                  },
                  {
                    "x": 159.56,
                    "y": 144.33,
                    "w": 11.95,
                    "t": 0.086
                  },
                  {
                    "x": 160.61,
                    "y": 144.01,
                    "w": 11.96,
                    "t": 0.088
                  },
                  {
                    "x": 161.67,
                    "y": 143.7,
                    "w": 11.98,
                    "t": 0.089
                  },
                  {
                    "x": 162.72,
                    "y": 143.39,
                    "w": 12.01,
                    "t": 0.09
                  },
                  {
                    "x": 163.78,
                    "y": 143.07,
                    "w": 12.05,
                    "t": 0.092
                  },
                  {
                    "x": 164.83,
                    "y": 142.77,
                    "w": 12.1,
                    "t": 0.093
                  },
                  {
                    "x": 165.89,
                    "y": 142.46,
                    "w": 12.16,
                    "t": 0.094
                  },
                  {
                    "x": 166.95,
                    "y": 142.16,
                    "w": 12.22,
                    "t": 0.095
                  },
                  {
                    "x": 168.01,
                    "y": 141.86,
                    "w": 12.28,
                    "t": 0.097
                  },
                  {
                    "x": 169.07,
                    "y": 141.56,
                    "w": 12.36,
                    "t": 0.098
                  },
                  {
                    "x": 170.12,
                    "y": 141.26,
                    "w": 12.43,
                    "t": 0.099
                  },
                  {
                    "x": 171.19,
                    "y": 140.98,
                    "w": 12.5,
                    "t": 0.101
                  },
                  {
                    "x": 172.25,
                    "y": 140.69,
                    "w": 12.58,
                    "t": 0.102
                  },
                  {
                    "x": 173.31,
                    "y": 140.4,
                    "w": 12.65,
                    "t": 0.103
                  },
                  {
                    "x": 174.37,
                    "y": 140.12,
                    "w": 12.72,
                    "t": 0.104
                  },
                  {
                    "x": 175.44,
                    "y": 139.85,
                    "w": 12.78,
                    "t": 0.106
                  },
                  {
                    "x": 176.5,
                    "y": 139.57,
                    "w": 12.83,
                    "t": 0.107
                  },
                  {
                    "x": 177.57,
                    "y": 139.31,
                    "w": 12.89,
                    "t": 0.108
                  },
                  {
                    "x": 178.64,
                    "y": 139.04,
                    "w": 12.92,
                    "t": 0.109
                  },
                  {
                    "x": 179.71,
                    "y": 138.78,
                    "w": 12.94,
                    "t": 0.11
                  },
                  {
                    "x": 180.78,
                    "y": 138.53,
                    "w": 12.97,
                    "t": 0.112
                  },
                  {
                    "x": 181.85,
                    "y": 138.27,
                    "w": 12.98,
                    "t": 0.113
                  },
                  {
                    "x": 182.92,
                    "y": 138.03,
                    "w": 12.99,
                    "t": 0.114
                  },
                  {
                    "x": 183.99,
                    "y": 137.79,
                    "w": 13.02,
                    "t": 0.115
                  },
                  {
                    "x": 185.07,
                    "y": 137.56,
                    "w": 13.03,
                    "t": 0.117
                  },
                  {
                    "x": 186.15,
                    "y": 137.33,
                    "w": 13.04,
                    "t": 0.118
                  },
                  {
                    "x": 187.22,
                    "y": 137.1,
                    "w": 13.06,
                    "t": 0.119
                  },
                  {
                    "x": 188.3,
                    "y": 136.89,
                    "w": 13.06,
                    "t": 0.12
                  },
                  {
                    "x": 189.38,
                    "y": 136.68,
                    "w": 13.09,
                    "t": 0.121
                  },
                  {
                    "x": 190.46,
                    "y": 136.47,
                    "w": 13.09,
                    "t": 0.123
                  },
                  {
                    "x": 191.54,
                    "y": 136.28,
                    "w": 13.08,
                    "t": 0.124
                  },
                  {
                    "x": 192.63,
                    "y": 136.08,
                    "w": 13.1,
                    "t": 0.125
                  },
                  {
                    "x": 193.71,
                    "y": 135.9,
                    "w": 13.1,
                    "t": 0.126
                  },
                  {
                    "x": 194.8,
                    "y": 135.72,
                    "w": 13.1,
                    "t": 0.127
                  },
                  {
                    "x": 195.88,
                    "y": 135.55,
                    "w": 13.1,
                    "t": 0.129
                  },
                  {
                    "x": 196.97,
                    "y": 135.39,
                    "w": 13.09,
                    "t": 0.13
                  },
                  {
                    "x": 198.06,
                    "y": 135.23,
                    "w": 13.09,
                    "t": 0.131
                  },
                  {
                    "x": 199.15,
                    "y": 135.08,
                    "w": 13.06,
                    "t": 0.132
                  },
                  {
                    "x": 200.24,
                    "y": 134.95,
                    "w": 13.01,
                    "t": 0.133
                  },
                  {
                    "x": 201.33,
                    "y": 134.82,
                    "w": 12.99,
                    "t": 0.134
                  },
                  {
                    "x": 202.43,
                    "y": 134.69,
                    "w": 12.92,
                    "t": 0.136
                  },
                  {
                    "x": 203.52,
                    "y": 134.58,
                    "w": 12.86,
                    "t": 0.137
                  },
                  {
                    "x": 204.62,
                    "y": 134.47,
                    "w": 12.81,
                    "t": 0.138
                  },
                  {
                    "x": 205.71,
                    "y": 134.37,
                    "w": 12.73,
                    "t": 0.139
                  },
                  {
                    "x": 206.81,
                    "y": 134.29,
                    "w": 12.67,
                    "t": 0.14
                  },
                  {
                    "x": 207.9,
                    "y": 134.21,
                    "w": 12.6,
                    "t": 0.141
                  },
                  {
                    "x": 209,
                    "y": 134.14,
                    "w": 12.52,
                    "t": 0.142
                  },
                  {
                    "x": 210.1,
                    "y": 134.08,
                    "w": 12.48,
                    "t": 0.144
                  },
                  {
                    "x": 211.2,
                    "y": 134.03,
                    "w": 12.4,
                    "t": 0.145
                  },
                  {
                    "x": 212.3,
                    "y": 133.99,
                    "w": 12.33,
                    "t": 0.146
                  },
                  {
                    "x": 213.4,
                    "y": 133.96,
                    "w": 12.3,
                    "t": 0.147
                  },
                  {
                    "x": 214.5,
                    "y": 133.94,
                    "w": 12.24,
                    "t": 0.148
                  },
                  {
                    "x": 215.6,
                    "y": 133.94,
                    "w": 12.21,
                    "t": 0.149
                  },
                  {
                    "x": 216.7,
                    "y": 133.93,
                    "w": 12.17,
                    "t": 0.15
                  },
                  {
                    "x": 217.8,
                    "y": 133.95,
                    "w": 12.11,
                    "t": 0.152
                  },
                  {
                    "x": 218.9,
                    "y": 133.97,
                    "w": 12.09,
                    "t": 0.153
                  },
                  {
                    "x": 220,
                    "y": 134,
                    "w": 12.05,
                    "t": 0.154
                  },
                  {
                    "x": 221.1,
                    "y": 134.04,
                    "w": 12,
                    "t": 0.155
                  },
                  {
                    "x": 222.2,
                    "y": 134.09,
                    "w": 12,
                    "t": 0.156
                  },
                  {
                    "x": 223.29,
                    "y": 134.14,
                    "w": 11.97,
                    "t": 0.157
                  },
                  {
                    "x": 224.39,
                    "y": 134.19,
                    "w": 11.96,
                    "t": 0.158
                  },
                  {
                    "x": 225.49,
                    "y": 134.24,
                    "w": 11.93,
                    "t": 0.159
                  },
                  {
                    "x": 226.59,
                    "y": 134.3,
                    "w": 11.9,
                    "t": 0.16
                  },
                  {
                    "x": 227.69,
                    "y": 134.36,
                    "w": 11.89,
                    "t": 0.161
                  },
                  {
                    "x": 228.79,
                    "y": 134.42,
                    "w": 11.85,
                    "t": 0.162
                  },
                  {
                    "x": 229.88,
                    "y": 134.5,
                    "w": 11.82,
                    "t": 0.163
                  },
                  {
                    "x": 230.98,
                    "y": 134.57,
                    "w": 11.8,
                    "t": 0.164
                  },
                  {
                    "x": 232.08,
                    "y": 134.64,
                    "w": 11.76,
                    "t": 0.165
                  },
                  {
                    "x": 233.18,
                    "y": 134.72,
                    "w": 11.73,
                    "t": 0.166
                  },
                  {
                    "x": 234.27,
                    "y": 134.8,
                    "w": 11.69,
                    "t": 0.167
                  },
                  {
                    "x": 235.37,
                    "y": 134.88,
                    "w": 11.66,
                    "t": 0.168
                  },
                  {
                    "x": 236.47,
                    "y": 134.97,
                    "w": 11.63,
                    "t": 0.169
                  },
                  {
                    "x": 237.56,
                    "y": 135.06,
                    "w": 11.6,
                    "t": 0.17
                  },
                  {
                    "x": 238.66,
                    "y": 135.16,
                    "w": 11.56,
                    "t": 0.171
                  },
                  {
                    "x": 239.76,
                    "y": 135.26,
                    "w": 11.54,
                    "t": 0.172
                  },
                  {
                    "x": 240.85,
                    "y": 135.35,
                    "w": 11.5,
                    "t": 0.173
                  },
                  {
                    "x": 241.95,
                    "y": 135.46,
                    "w": 11.46,
                    "t": 0.174
                  },
                  {
                    "x": 243.04,
                    "y": 135.57,
                    "w": 11.44,
                    "t": 0.175
                  },
                  {
                    "x": 244.13,
                    "y": 135.68,
                    "w": 11.4,
                    "t": 0.176
                  },
                  {
                    "x": 245.23,
                    "y": 135.8,
                    "w": 11.37,
                    "t": 0.177
                  },
                  {
                    "x": 246.32,
                    "y": 135.92,
                    "w": 11.35,
                    "t": 0.178
                  },
                  {
                    "x": 247.41,
                    "y": 136.04,
                    "w": 11.31,
                    "t": 0.179
                  },
                  {
                    "x": 248.51,
                    "y": 136.17,
                    "w": 11.27,
                    "t": 0.18
                  },
                  {
                    "x": 249.6,
                    "y": 136.3,
                    "w": 11.25,
                    "t": 0.181
                  },
                  {
                    "x": 250.69,
                    "y": 136.43,
                    "w": 11.21,
                    "t": 0.182
                  },
                  {
                    "x": 251.78,
                    "y": 136.57,
                    "w": 11.17,
                    "t": 0.183
                  },
                  {
                    "x": 252.87,
                    "y": 136.71,
                    "w": 11.14,
                    "t": 0.184
                  },
                  {
                    "x": 253.96,
                    "y": 136.85,
                    "w": 11.09,
                    "t": 0.185
                  },
                  {
                    "x": 255.05,
                    "y": 137,
                    "w": 11.05,
                    "t": 0.186
                  },
                  {
                    "x": 256.14,
                    "y": 137.16,
                    "w": 11.01,
                    "t": 0.187
                  },
                  {
                    "x": 257.23,
                    "y": 137.31,
                    "w": 10.96,
                    "t": 0.188
                  },
                  {
                    "x": 258.32,
                    "y": 137.47,
                    "w": 10.92,
                    "t": 0.189
                  },
                  {
                    "x": 259.41,
                    "y": 137.64,
                    "w": 10.88,
                    "t": 0.189
                  },
                  {
                    "x": 260.49,
                    "y": 137.81,
                    "w": 10.83,
                    "t": 0.19
                  },
                  {
                    "x": 261.58,
                    "y": 137.98,
                    "w": 10.8,
                    "t": 0.191
                  },
                  {
                    "x": 262.67,
                    "y": 138.16,
                    "w": 10.76,
                    "t": 0.192
                  },
                  {
                    "x": 263.75,
                    "y": 138.34,
                    "w": 10.71,
                    "t": 0.193
                  },
                  {
                    "x": 264.84,
                    "y": 138.53,
                    "w": 10.68,
                    "t": 0.194
                  },
                  {
                    "x": 265.92,
                    "y": 138.71,
                    "w": 10.64,
                    "t": 0.195
                  },
                  {
                    "x": 267,
                    "y": 138.91,
                    "w": 10.6,
                    "t": 0.196
                  },
                  {
                    "x": 268.08,
                    "y": 139.11,
                    "w": 10.58,
                    "t": 0.197
                  },
                  {
                    "x": 269.17,
                    "y": 139.31,
                    "w": 10.55,
                    "t": 0.198
                  },
                  {
                    "x": 270.24,
                    "y": 139.52,
                    "w": 10.52,
                    "t": 0.199
                  },
                  {
                    "x": 271.32,
                    "y": 139.74,
                    "w": 10.51,
                    "t": 0.2
                  },
                  {
                    "x": 272.4,
                    "y": 139.95,
                    "w": 10.49,
                    "t": 0.201
                  },
                  {
                    "x": 273.48,
                    "y": 140.18,
                    "w": 10.45,
                    "t": 0.202
                  },
                  {
                    "x": 274.56,
                    "y": 140.4,
                    "w": 10.45,
                    "t": 0.203
                  },
                  {
                    "x": 275.63,
                    "y": 140.63,
                    "w": 10.42,
                    "t": 0.204
                  },
                  {
                    "x": 276.7,
                    "y": 140.87,
                    "w": 10.39,
                    "t": 0.205
                  },
                  {
                    "x": 277.78,
                    "y": 141.12,
                    "w": 10.39,
                    "t": 0.206
                  },
                  {
                    "x": 278.85,
                    "y": 141.36,
                    "w": 10.36,
                    "t": 0.207
                  },
                  {
                    "x": 279.92,
                    "y": 141.62,
                    "w": 10.32,
                    "t": 0.208
                  },
                  {
                    "x": 280.99,
                    "y": 141.87,
                    "w": 10.32,
                    "t": 0.209
                  },
                  {
                    "x": 282.06,
                    "y": 142.13,
                    "w": 10.27,
                    "t": 0.21
                  },
                  {
                    "x": 283.12,
                    "y": 142.41,
                    "w": 10.22,
                    "t": 0.211
                  },
                  {
                    "x": 284.19,
                    "y": 142.68,
                    "w": 10.21,
                    "t": 0.212
                  },
                  {
                    "x": 285.25,
                    "y": 142.96,
                    "w": 10.16,
                    "t": 0.213
                  },
                  {
                    "x": 286.31,
                    "y": 143.25,
                    "w": 10.11,
                    "t": 0.214
                  },
                  {
                    "x": 287.37,
                    "y": 143.54,
                    "w": 10.09,
                    "t": 0.215
                  },
                  {
                    "x": 288.43,
                    "y": 143.84,
                    "w": 10.03,
                    "t": 0.216
                  },
                  {
                    "x": 289.49,
                    "y": 144.15,
                    "w": 9.98,
                    "t": 0.217
                  },
                  {
                    "x": 290.55,
                    "y": 144.46,
                    "w": 9.96,
                    "t": 0.217
                  },
                  {
                    "x": 291.6,
                    "y": 144.77,
                    "w": 9.9,
                    "t": 0.218
                  },
                  {
                    "x": 292.65,
                    "y": 145.1,
                    "w": 9.86,
                    "t": 0.219
                  },
                  {
                    "x": 293.7,
                    "y": 145.43,
                    "w": 9.82,
                    "t": 0.22
                  },
                  {
                    "x": 294.75,
                    "y": 145.77,
                    "w": 9.76,
                    "t": 0.221
                  },
                  {
                    "x": 295.79,
                    "y": 146.11,
                    "w": 9.72,
                    "t": 0.222
                  },
                  {
                    "x": 296.83,
                    "y": 146.46,
                    "w": 9.67,
                    "t": 0.223
                  },
                  {
                    "x": 297.87,
                    "y": 146.82,
                    "w": 9.61,
                    "t": 0.224
                  },
                  {
                    "x": 298.91,
                    "y": 147.19,
                    "w": 9.57,
                    "t": 0.225
                  },
                  {
                    "x": 299.95,
                    "y": 147.56,
                    "w": 9.51,
                    "t": 0.226
                  },
                  {
                    "x": 300.98,
                    "y": 147.94,
                    "w": 9.44,
                    "t": 0.227
                  },
                  {
                    "x": 302,
                    "y": 148.33,
                    "w": 9.41,
                    "t": 0.228
                  },
                  {
                    "x": 303.03,
                    "y": 148.72,
                    "w": 9.32,
                    "t": 0.229
                  },
                  {
                    "x": 304.05,
                    "y": 149.14,
                    "w": 9.24,
                    "t": 0.23
                  },
                  {
                    "x": 305.07,
                    "y": 149.55,
                    "w": 9.2,
                    "t": 0.231
                  },
                  {
                    "x": 306.09,
                    "y": 149.97,
                    "w": 9.1,
                    "t": 0.232
                  },
                  {
                    "x": 307.1,
                    "y": 150.4,
                    "w": 9.03,
                    "t": 0.233
                  },
                  {
                    "x": 308.11,
                    "y": 150.84,
                    "w": 8.96,
                    "t": 0.234
                  },
                  {
                    "x": 309.11,
                    "y": 151.29,
                    "w": 8.86,
                    "t": 0.235
                  },
                  {
                    "x": 310.11,
                    "y": 151.75,
                    "w": 8.81,
                    "t": 0.236
                  },
                  {
                    "x": 311.11,
                    "y": 152.21,
                    "w": 8.72,
                    "t": 0.237
                  },
                  {
                    "x": 312.1,
                    "y": 152.69,
                    "w": 8.62,
                    "t": 0.238
                  },
                  {
                    "x": 313.08,
                    "y": 153.18,
                    "w": 8.57,
                    "t": 0.239
                  },
                  {
                    "x": 314.07,
                    "y": 153.67,
                    "w": 8.47,
                    "t": 0.24
                  },
                  {
                    "x": 315.04,
                    "y": 154.19,
                    "w": 8.39,
                    "t": 0.241
                  },
                  {
                    "x": 316.01,
                    "y": 154.7,
                    "w": 8.33,
                    "t": 0.242
                  },
                  {
                    "x": 316.98,
                    "y": 155.23,
                    "w": 8.23,
                    "t": 0.243
                  },
                  {
                    "x": 317.93,
                    "y": 155.77,
                    "w": 8.19,
                    "t": 0.244
                  },
                  {
                    "x": 318.89,
                    "y": 156.32,
                    "w": 8.11,
                    "t": 0.245
                  },
                  {
                    "x": 319.83,
                    "y": 156.89,
                    "w": 8.03,
                    "t": 0.245
                  },
                  {
                    "x": 320.77,
                    "y": 157.46,
                    "w": 8,
                    "t": 0.246
                  },
                  {
                    "x": 321.7,
                    "y": 158.05,
                    "w": 7.93,
                    "t": 0.247
                  },
                  {
                    "x": 322.62,
                    "y": 158.65,
                    "w": 7.9,
                    "t": 0.248
                  },
                  {
                    "x": 323.54,
                    "y": 159.25,
                    "w": 7.83,
                    "t": 0.249
                  },
                  {
                    "x": 324.44,
                    "y": 159.89,
                    "w": 7.8,
                    "t": 0.25
                  },
                  {
                    "x": 325.34,
                    "y": 160.52,
                    "w": 7.88,
                    "t": 0.251
                  },
                  {
                    "x": 326.22,
                    "y": 161.17,
                    "w": 8.01,
                    "t": 0.252
                  },
                  {
                    "x": 327.1,
                    "y": 161.84,
                    "w": 8.1,
                    "t": 0.253
                  },
                  {
                    "x": 327.97,
                    "y": 162.51,
                    "w": 8.23,
                    "t": 0.254
                  },
                  {
                    "x": 328.82,
                    "y": 163.21,
                    "w": 8.36,
                    "t": 0.255
                  },
                  {
                    "x": 329.66,
                    "y": 163.91,
                    "w": 8.45,
                    "t": 0.256
                  },
                  {
                    "x": 330.49,
                    "y": 164.64,
                    "w": 8.57,
                    "t": 0.257
                  },
                  {
                    "x": 331.31,
                    "y": 165.37,
                    "w": 8.65,
                    "t": 0.258
                  },
                  {
                    "x": 332.12,
                    "y": 166.12,
                    "w": 8.77,
                    "t": 0.259
                  },
                  {
                    "x": 332.9,
                    "y": 166.89,
                    "w": 8.86,
                    "t": 0.26
                  },
                  {
                    "x": 333.69,
                    "y": 167.66,
                    "w": 8.92,
                    "t": 0.261
                  },
                  {
                    "x": 334.44,
                    "y": 168.46,
                    "w": 9.01,
                    "t": 0.262
                  },
                  {
                    "x": 335.19,
                    "y": 169.26,
                    "w": 9.05,
                    "t": 0.263
                  },
                  {
                    "x": 335.94,
                    "y": 170.08,
                    "w": 9.13,
                    "t": 0.264
                  },
                  {
                    "x": 336.65,
                    "y": 170.91,
                    "w": 9.18,
                    "t": 0.265
                  },
                  {
                    "x": 337.37,
                    "y": 171.74,
                    "w": 9.22,
                    "t": 0.266
                  },
                  {
                    "x": 338.07,
                    "y": 172.6,
                    "w": 9.29,
                    "t": 0.267
                  },
                  {
                    "x": 338.75,
                    "y": 173.46,
                    "w": 9.31,
                    "t": 0.268
                  },
                  {
                    "x": 339.43,
                    "y": 174.32,
                    "w": 9.37,
                    "t": 0.269
                  },
                  {
                    "x": 340.08,
                    "y": 175.21,
                    "w": 9.41,
                    "t": 0.27
                  },
                  {
                    "x": 340.74,
                    "y": 176.09,
                    "w": 9.45,
                    "t": 0.271
                  },
                  {
                    "x": 341.37,
                    "y": 176.99,
                    "w": 9.52,
                    "t": 0.272
                  },
                  {
                    "x": 342,
                    "y": 177.9,
                    "w": 9.54,
                    "t": 0.273
                  },
                  {
                    "x": 342.62,
                    "y": 178.8,
                    "w": 9.62,
                    "t": 0.274
                  },
                  {
                    "x": 343.21,
                    "y": 179.73,
                    "w": 9.69,
                    "t": 0.275
                  },
                  {
                    "x": 343.81,
                    "y": 180.65,
                    "w": 9.73,
                    "t": 0.276
                  },
                  {
                    "x": 344.38,
                    "y": 181.59,
                    "w": 9.82,
                    "t": 0.277
                  },
                  {
                    "x": 344.95,
                    "y": 182.53,
                    "w": 9.87,
                    "t": 0.278
                  },
                  {
                    "x": 345.52,
                    "y": 183.48,
                    "w": 9.95,
                    "t": 0.279
                  },
                  {
                    "x": 346.06,
                    "y": 184.44,
                    "w": 10.04,
                    "t": 0.279
                  },
                  {
                    "x": 346.59,
                    "y": 185.39,
                    "w": 10.08,
                    "t": 0.28
                  },
                  {
                    "x": 347.12,
                    "y": 186.36,
                    "w": 10.17,
                    "t": 0.281
                  },
                  {
                    "x": 347.64,
                    "y": 187.33,
                    "w": 10.24,
                    "t": 0.282
                  },
                  {
                    "x": 348.15,
                    "y": 188.31,
                    "w": 10.29,
                    "t": 0.283
                  },
                  {
                    "x": 348.64,
                    "y": 189.29,
                    "w": 10.38,
                    "t": 0.284
                  },
                  {
                    "x": 349.13,
                    "y": 190.27,
                    "w": 10.41,
                    "t": 0.285
                  },
                  {
                    "x": 349.61,
                    "y": 191.26,
                    "w": 10.48,
                    "t": 0.286
                  },
                  {
                    "x": 350.08,
                    "y": 192.26,
                    "w": 10.54,
                    "t": 0.286
                  },
                  {
                    "x": 350.54,
                    "y": 193.26,
                    "w": 10.56,
                    "t": 0.287
                  },
                  {
                    "x": 351,
                    "y": 194.26,
                    "w": 10.61,
                    "t": 0.288
                  },
                  {
                    "x": 351.43,
                    "y": 195.27,
                    "w": 10.64,
                    "t": 0.289
                  },
                  {
                    "x": 351.87,
                    "y": 196.28,
                    "w": 10.64,
                    "t": 0.29
                  },
                  {
                    "x": 352.3,
                    "y": 197.29,
                    "w": 10.66,
                    "t": 0.291
                  },
                  {
                    "x": 352.71,
                    "y": 198.31,
                    "w": 10.65,
                    "t": 0.291
                  },
                  {
                    "x": 353.13,
                    "y": 199.33,
                    "w": 10.64,
                    "t": 0.292
                  },
                  {
                    "x": 353.53,
                    "y": 200.35,
                    "w": 10.64,
                    "t": 0.293
                  },
                  {
                    "x": 353.92,
                    "y": 201.38,
                    "w": 10.61,
                    "t": 0.294
                  },
                  {
                    "x": 354.32,
                    "y": 202.41,
                    "w": 10.59,
                    "t": 0.295
                  },
                  {
                    "x": 354.69,
                    "y": 203.44,
                    "w": 10.58,
                    "t": 0.296
                  },
                  {
                    "x": 355.06,
                    "y": 204.48,
                    "w": 10.53,
                    "t": 0.296
                  },
                  {
                    "x": 355.44,
                    "y": 205.51,
                    "w": 10.52,
                    "t": 0.297
                  },
                  {
                    "x": 355.79,
                    "y": 206.55,
                    "w": 10.51,
                    "t": 0.298
                  },
                  {
                    "x": 356.14,
                    "y": 207.59,
                    "w": 10.46,
                    "t": 0.299
                  },
                  {
                    "x": 356.49,
                    "y": 208.64,
                    "w": 10.45,
                    "t": 0.3
                  },
                  {
                    "x": 356.82,
                    "y": 209.69,
                    "w": 10.45,
                    "t": 0.301
                  },
                  {
                    "x": 357.16,
                    "y": 210.73,
                    "w": 10.42,
                    "t": 0.301
                  },
                  {
                    "x": 357.48,
                    "y": 211.78,
                    "w": 10.43,
                    "t": 0.302
                  },
                  {
                    "x": 357.8,
                    "y": 212.84,
                    "w": 10.42,
                    "t": 0.303
                  },
                  {
                    "x": 358.11,
                    "y": 213.89,
                    "w": 10.41,
                    "t": 0.304
                  },
                  {
                    "x": 358.42,
                    "y": 214.95,
                    "w": 10.41,
                    "t": 0.305
                  },
                  {
                    "x": 358.72,
                    "y": 216.01,
                    "w": 10.4,
                    "t": 0.305
                  },
                  {
                    "x": 359.02,
                    "y": 217.07,
                    "w": 10.39,
                    "t": 0.306
                  },
                  {
                    "x": 359.31,
                    "y": 218.13,
                    "w": 10.39,
                    "t": 0.307
                  },
                  {
                    "x": 359.59,
                    "y": 219.19,
                    "w": 10.38,
                    "t": 0.308
                  },
                  {
                    "x": 359.87,
                    "y": 220.25,
                    "w": 10.37,
                    "t": 0.309
                  },
                  {
                    "x": 360.14,
                    "y": 221.32,
                    "w": 10.36,
                    "t": 0.309
                  },
                  {
                    "x": 360.4,
                    "y": 222.39,
                    "w": 10.35,
                    "t": 0.31
                  },
                  {
                    "x": 360.67,
                    "y": 223.46,
                    "w": 10.33,
                    "t": 0.311
                  },
                  {
                    "x": 360.92,
                    "y": 224.53,
                    "w": 10.33,
                    "t": 0.312
                  },
                  {
                    "x": 361.17,
                    "y": 225.6,
                    "w": 10.3,
                    "t": 0.312
                  },
                  {
                    "x": 361.42,
                    "y": 226.67,
                    "w": 10.29,
                    "t": 0.313
                  },
                  {
                    "x": 361.66,
                    "y": 227.74,
                    "w": 10.28,
                    "t": 0.314
                  },
                  {
                    "x": 361.89,
                    "y": 228.82,
                    "w": 10.25,
                    "t": 0.315
                  },
                  {
                    "x": 362.13,
                    "y": 229.89,
                    "w": 10.24,
                    "t": 0.316
                  },
                  {
                    "x": 362.35,
                    "y": 230.97,
                    "w": 10.24,
                    "t": 0.316
                  },
                  {
                    "x": 362.57,
                    "y": 232.05,
                    "w": 10.23,
                    "t": 0.317
                  },
                  {
                    "x": 362.79,
                    "y": 233.12,
                    "w": 10.24,
                    "t": 0.318
                  },
                  {
                    "x": 363,
                    "y": 234.2,
                    "w": 10.25,
                    "t": 0.319
                  },
                  {
                    "x": 363.21,
                    "y": 235.28,
                    "w": 10.24,
                    "t": 0.319
                  },
                  {
                    "x": 363.42,
                    "y": 236.37,
                    "w": 10.25,
                    "t": 0.32
                  },
                  {
                    "x": 363.61,
                    "y": 237.45,
                    "w": 10.27,
                    "t": 0.321
                  },
                  {
                    "x": 363.8,
                    "y": 238.53,
                    "w": 10.26,
                    "t": 0.322
                  },
                  {
                    "x": 364,
                    "y": 239.61,
                    "w": 10.27,
                    "t": 0.323
                  },
                  {
                    "x": 364.18,
                    "y": 240.7,
                    "w": 10.28,
                    "t": 0.323
                  },
                  {
                    "x": 364.36,
                    "y": 241.78,
                    "w": 10.27,
                    "t": 0.324
                  },
                  {
                    "x": 364.54,
                    "y": 242.87,
                    "w": 10.27,
                    "t": 0.325
                  },
                  {
                    "x": 364.71,
                    "y": 243.96,
                    "w": 10.27,
                    "t": 0.326
                  },
                  {
                    "x": 364.88,
                    "y": 245.04,
                    "w": 10.25,
                    "t": 0.326
                  },
                  {
                    "x": 365.05,
                    "y": 246.13,
                    "w": 10.24,
                    "t": 0.327
                  },
                  {
                    "x": 365.2,
                    "y": 247.22,
                    "w": 10.21,
                    "t": 0.328
                  },
                  {
                    "x": 365.36,
                    "y": 248.31,
                    "w": 10.17,
                    "t": 0.329
                  },
                  {
                    "x": 365.52,
                    "y": 249.4,
                    "w": 10.14,
                    "t": 0.329
                  },
                  {
                    "x": 365.66,
                    "y": 250.49,
                    "w": 10.1,
                    "t": 0.33
                  },
                  {
                    "x": 365.81,
                    "y": 251.58,
                    "w": 10.05,
                    "t": 0.331
                  },
                  {
                    "x": 365.95,
                    "y": 252.67,
                    "w": 10.01,
                    "t": 0.332
                  },
                  {
                    "x": 366.09,
                    "y": 253.76,
                    "w": 9.96,
                    "t": 0.332
                  },
                  {
                    "x": 366.22,
                    "y": 254.85,
                    "w": 9.91,
                    "t": 0.333
                  },
                  {
                    "x": 366.35,
                    "y": 255.94,
                    "w": 9.88,
                    "t": 0.334
                  },
                  {
                    "x": 366.48,
                    "y": 257.04,
                    "w": 9.84,
                    "t": 0.335
                  },
                  {
                    "x": 366.6,
                    "y": 258.13,
                    "w": 9.8,
                    "t": 0.336
                  },
                  {
                    "x": 366.72,
                    "y": 259.22,
                    "w": 9.78,
                    "t": 0.336
                  },
                  {
                    "x": 366.83,
                    "y": 260.32,
                    "w": 9.76,
                    "t": 0.337
                  },
                  {
                    "x": 366.95,
                    "y": 261.41,
                    "w": 9.75,
                    "t": 0.338
                  },
                  {
                    "x": 367.06,
                    "y": 262.5,
                    "w": 9.75,
                    "t": 0.339
                  },
                  {
                    "x": 367.16,
                    "y": 263.6,
                    "w": 9.76,
                    "t": 0.339
                  },
                  {
                    "x": 367.27,
                    "y": 264.69,
                    "w": 9.77,
                    "t": 0.34
                  },
                  {
                    "x": 367.36,
                    "y": 265.79,
                    "w": 9.78,
                    "t": 0.341
                  },
                  {
                    "x": 367.46,
                    "y": 266.89,
                    "w": 9.79,
                    "t": 0.342
                  },
                  {
                    "x": 367.55,
                    "y": 267.98,
                    "w": 9.81,
                    "t": 0.342
                  },
                  {
                    "x": 367.64,
                    "y": 269.08,
                    "w": 9.83,
                    "t": 0.343
                  },
                  {
                    "x": 367.73,
                    "y": 270.18,
                    "w": 9.84,
                    "t": 0.344
                  },
                  {
                    "x": 367.81,
                    "y": 271.27,
                    "w": 9.86,
                    "t": 0.345
                  },
                  {
                    "x": 367.89,
                    "y": 272.37,
                    "w": 9.88,
                    "t": 0.345
                  },
                  {
                    "x": 367.96,
                    "y": 273.47,
                    "w": 9.9,
                    "t": 0.346
                  },
                  {
                    "x": 368.04,
                    "y": 274.56,
                    "w": 9.92,
                    "t": 0.347
                  },
                  {
                    "x": 368.11,
                    "y": 275.66,
                    "w": 9.94,
                    "t": 0.348
                  },
                  {
                    "x": 368.17,
                    "y": 276.76,
                    "w": 9.96,
                    "t": 0.348
                  },
                  {
                    "x": 368.24,
                    "y": 277.86,
                    "w": 9.98,
                    "t": 0.349
                  },
                  {
                    "x": 368.3,
                    "y": 278.96,
                    "w": 10,
                    "t": 0.35
                  },
                  {
                    "x": 368.36,
                    "y": 280.06,
                    "w": 10.02,
                    "t": 0.351
                  },
                  {
                    "x": 368.41,
                    "y": 281.15,
                    "w": 10.04,
                    "t": 0.351
                  },
                  {
                    "x": 368.47,
                    "y": 282.25,
                    "w": 10.08,
                    "t": 0.352
                  },
                  {
                    "x": 368.52,
                    "y": 283.35,
                    "w": 10.11,
                    "t": 0.353
                  },
                  {
                    "x": 368.57,
                    "y": 284.45,
                    "w": 10.16,
                    "t": 0.354
                  },
                  {
                    "x": 368.61,
                    "y": 285.55,
                    "w": 10.21,
                    "t": 0.354
                  },
                  {
                    "x": 368.65,
                    "y": 286.65,
                    "w": 10.26,
                    "t": 0.355
                  },
                  {
                    "x": 368.69,
                    "y": 287.75,
                    "w": 10.31,
                    "t": 0.356
                  },
                  {
                    "x": 368.73,
                    "y": 288.85,
                    "w": 10.37,
                    "t": 0.356
                  },
                  {
                    "x": 368.77,
                    "y": 289.95,
                    "w": 10.42,
                    "t": 0.357
                  },
                  {
                    "x": 368.8,
                    "y": 291.05,
                    "w": 10.48,
                    "t": 0.358
                  },
                  {
                    "x": 368.83,
                    "y": 292.15,
                    "w": 10.52,
                    "t": 0.359
                  },
                  {
                    "x": 368.86,
                    "y": 293.25,
                    "w": 10.56,
                    "t": 0.359
                  },
                  {
                    "x": 368.88,
                    "y": 294.35,
                    "w": 10.6,
                    "t": 0.36
                  },
                  {
                    "x": 368.9,
                    "y": 295.44,
                    "w": 10.63,
                    "t": 0.361
                  },
                  {
                    "x": 368.92,
                    "y": 296.54,
                    "w": 10.65,
                    "t": 0.362
                  },
                  {
                    "x": 368.94,
                    "y": 297.64,
                    "w": 10.66,
                    "t": 0.362
                  },
                  {
                    "x": 368.95,
                    "y": 298.74,
                    "w": 10.67,
                    "t": 0.363
                  },
                  {
                    "x": 368.96,
                    "y": 299.84,
                    "w": 10.67,
                    "t": 0.364
                  },
                  {
                    "x": 368.97,
                    "y": 300.94,
                    "w": 10.67,
                    "t": 0.365
                  },
                  {
                    "x": 368.98,
                    "y": 302.04,
                    "w": 10.67,
                    "t": 0.365
                  },
                  {
                    "x": 368.98,
                    "y": 303.14,
                    "w": 10.66,
                    "t": 0.366
                  },
                  {
                    "x": 368.98,
                    "y": 304.24,
                    "w": 10.65,
                    "t": 0.367
                  },
                  {
                    "x": 368.98,
                    "y": 305.34,
                    "w": 10.65,
                    "t": 0.367
                  },
                  {
                    "x": 368.97,
                    "y": 306.44,
                    "w": 10.64,
                    "t": 0.368
                  },
                  {
                    "x": 368.97,
                    "y": 307.54,
                    "w": 10.62,
                    "t": 0.369
                  },
                  {
                    "x": 368.96,
                    "y": 308.64,
                    "w": 10.61,
                    "t": 0.37
                  },
                  {
                    "x": 368.94,
                    "y": 309.74,
                    "w": 10.59,
                    "t": 0.37
                  },
                  {
                    "x": 368.93,
                    "y": 310.84,
                    "w": 10.57,
                    "t": 0.371
                  },
                  {
                    "x": 368.91,
                    "y": 311.94,
                    "w": 10.55,
                    "t": 0.372
                  },
                  {
                    "x": 368.89,
                    "y": 313.04,
                    "w": 10.52,
                    "t": 0.372
                  },
                  {
                    "x": 368.86,
                    "y": 314.14,
                    "w": 10.5,
                    "t": 0.373
                  },
                  {
                    "x": 368.83,
                    "y": 315.24,
                    "w": 10.48,
                    "t": 0.374
                  },
                  {
                    "x": 368.8,
                    "y": 316.34,
                    "w": 10.44,
                    "t": 0.375
                  },
                  {
                    "x": 368.77,
                    "y": 317.44,
                    "w": 10.42,
                    "t": 0.375
                  },
                  {
                    "x": 368.73,
                    "y": 318.54,
                    "w": 10.39,
                    "t": 0.376
                  },
                  {
                    "x": 368.69,
                    "y": 319.64,
                    "w": 10.36,
                    "t": 0.377
                  },
                  {
                    "x": 368.65,
                    "y": 320.74,
                    "w": 10.33,
                    "t": 0.377
                  },
                  {
                    "x": 368.61,
                    "y": 321.84,
                    "w": 10.3,
                    "t": 0.378
                  },
                  {
                    "x": 368.56,
                    "y": 322.94,
                    "w": 10.26,
                    "t": 0.379
                  },
                  {
                    "x": 368.51,
                    "y": 324.04,
                    "w": 10.23,
                    "t": 0.379
                  },
                  {
                    "x": 368.45,
                    "y": 325.14,
                    "w": 10.19,
                    "t": 0.38
                  },
                  {
                    "x": 368.39,
                    "y": 326.23,
                    "w": 10.15,
                    "t": 0.381
                  },
                  {
                    "x": 368.33,
                    "y": 327.33,
                    "w": 10.11,
                    "t": 0.381
                  },
                  {
                    "x": 368.26,
                    "y": 328.43,
                    "w": 10.07,
                    "t": 0.382
                  },
                  {
                    "x": 368.2,
                    "y": 329.53,
                    "w": 10.02,
                    "t": 0.383
                  },
                  {
                    "x": 368.13,
                    "y": 330.63,
                    "w": 9.97,
                    "t": 0.383
                  },
                  {
                    "x": 368.05,
                    "y": 331.72,
                    "w": 9.92,
                    "t": 0.384
                  },
                  {
                    "x": 367.97,
                    "y": 332.82,
                    "w": 9.87,
                    "t": 0.385
                  },
                  {
                    "x": 367.89,
                    "y": 333.92,
                    "w": 9.82,
                    "t": 0.386
                  },
                  {
                    "x": 367.8,
                    "y": 335.01,
                    "w": 9.76,
                    "t": 0.386
                  },
                  {
                    "x": 367.72,
                    "y": 336.11,
                    "w": 9.69,
                    "t": 0.387
                  },
                  {
                    "x": 367.62,
                    "y": 337.21,
                    "w": 9.64,
                    "t": 0.388
                  },
                  {
                    "x": 367.52,
                    "y": 338.3,
                    "w": 9.57,
                    "t": 0.388
                  },
                  {
                    "x": 367.43,
                    "y": 339.4,
                    "w": 9.5,
                    "t": 0.389
                  },
                  {
                    "x": 367.32,
                    "y": 340.49,
                    "w": 9.44,
                    "t": 0.39
                  },
                  {
                    "x": 367.21,
                    "y": 341.59,
                    "w": 9.37,
                    "t": 0.39
                  },
                  {
                    "x": 367.1,
                    "y": 342.68,
                    "w": 9.3,
                    "t": 0.391
                  },
                  {
                    "x": 366.99,
                    "y": 343.78,
                    "w": 9.24,
                    "t": 0.391
                  },
                  {
                    "x": 366.86,
                    "y": 344.87,
                    "w": 9.17,
                    "t": 0.392
                  },
                  {
                    "x": 366.74,
                    "y": 345.96,
                    "w": 9.1,
                    "t": 0.393
                  },
                  {
                    "x": 366.61,
                    "y": 347.05,
                    "w": 9.04,
                    "t": 0.393
                  },
                  {
                    "x": 366.48,
                    "y": 348.15,
                    "w": 8.97,
                    "t": 0.394
                  },
                  {
                    "x": 366.35,
                    "y": 349.24,
                    "w": 8.91,
                    "t": 0.395
                  },
                  {
                    "x": 366.2,
                    "y": 350.33,
                    "w": 8.86,
                    "t": 0.395
                  },
                  {
                    "x": 366.06,
                    "y": 351.42,
                    "w": 8.79,
                    "t": 0.396
                  },
                  {
                    "x": 365.91,
                    "y": 352.51,
                    "w": 8.73,
                    "t": 0.397
                  },
                  {
                    "x": 365.75,
                    "y": 353.6,
                    "w": 8.67,
                    "t": 0.397
                  },
                  {
                    "x": 365.59,
                    "y": 354.69,
                    "w": 8.6,
                    "t": 0.398
                  },
                  {
                    "x": 365.43,
                    "y": 355.77,
                    "w": 8.53,
                    "t": 0.399
                  },
                  {
                    "x": 365.26,
                    "y": 356.86,
                    "w": 8.46,
                    "t": 0.399
                  },
                  {
                    "x": 365.09,
                    "y": 357.95,
                    "w": 8.39,
                    "t": 0.4
                  },
                  {
                    "x": 364.91,
                    "y": 359.03,
                    "w": 8.32,
                    "t": 0.401
                  },
                  {
                    "x": 364.72,
                    "y": 360.12,
                    "w": 8.25,
                    "t": 0.401
                  },
                  {
                    "x": 364.54,
                    "y": 361.2,
                    "w": 8.18,
                    "t": 0.402
                  },
                  {
                    "x": 364.35,
                    "y": 362.28,
                    "w": 8.11,
                    "t": 0.402
                  },
                  {
                    "x": 364.14,
                    "y": 363.36,
                    "w": 8.05,
                    "t": 0.403
                  },
                  {
                    "x": 363.94,
                    "y": 364.45,
                    "w": 7.98,
                    "t": 0.404
                  },
                  {
                    "x": 363.73,
                    "y": 365.53,
                    "w": 7.93,
                    "t": 0.404
                  },
                  {
                    "x": 363.51,
                    "y": 366.6,
                    "w": 7.87,
                    "t": 0.405
                  },
                  {
                    "x": 363.29,
                    "y": 367.68,
                    "w": 7.82,
                    "t": 0.406
                  },
                  {
                    "x": 363.06,
                    "y": 368.76,
                    "w": 7.77,
                    "t": 0.406
                  },
                  {
                    "x": 362.82,
                    "y": 369.83,
                    "w": 7.72,
                    "t": 0.407
                  },
                  {
                    "x": 362.59,
                    "y": 370.91,
                    "w": 7.67,
                    "t": 0.408
                  },
                  {
                    "x": 362.34,
                    "y": 371.98,
                    "w": 7.63,
                    "t": 0.408
                  },
                  {
                    "x": 362.08,
                    "y": 373.05,
                    "w": 7.58,
                    "t": 0.409
                  },
                  {
                    "x": 361.83,
                    "y": 374.12,
                    "w": 7.54,
                    "t": 0.41
                  },
                  {
                    "x": 361.56,
                    "y": 375.18,
                    "w": 7.5,
                    "t": 0.41
                  },
                  {
                    "x": 361.28,
                    "y": 376.25,
                    "w": 7.45,
                    "t": 0.411
                  },
                  {
                    "x": 361.01,
                    "y": 377.31,
                    "w": 7.42,
                    "t": 0.411
                  },
                  {
                    "x": 360.71,
                    "y": 378.37,
                    "w": 7.38,
                    "t": 0.412
                  },
                  {
                    "x": 360.42,
                    "y": 379.43,
                    "w": 7.34,
                    "t": 0.413
                  },
                  {
                    "x": 360.12,
                    "y": 380.49,
                    "w": 7.3,
                    "t": 0.413
                  },
                  {
                    "x": 359.8,
                    "y": 381.55,
                    "w": 7.27,
                    "t": 0.414
                  },
                  {
                    "x": 359.49,
                    "y": 382.6,
                    "w": 7.23,
                    "t": 0.415
                  },
                  {
                    "x": 359.16,
                    "y": 383.65,
                    "w": 7.2,
                    "t": 0.415
                  },
                  {
                    "x": 358.82,
                    "y": 384.7,
                    "w": 7.16,
                    "t": 0.416
                  },
                  {
                    "x": 358.49,
                    "y": 385.74,
                    "w": 7.13,
                    "t": 0.417
                  },
                  {
                    "x": 358.13,
                    "y": 386.78,
                    "w": 7.1,
                    "t": 0.417
                  },
                  {
                    "x": 357.77,
                    "y": 387.82,
                    "w": 7.07,
                    "t": 0.418
                  },
                  {
                    "x": 357.4,
                    "y": 388.86,
                    "w": 7.04,
                    "t": 0.419
                  },
                  {
                    "x": 357.02,
                    "y": 389.89,
                    "w": 7,
                    "t": 0.419
                  },
                  {
                    "x": 356.63,
                    "y": 390.92,
                    "w": 6.97,
                    "t": 0.42
                  },
                  {
                    "x": 356.23,
                    "y": 391.94,
                    "w": 6.94,
                    "t": 0.421
                  },
                  {
                    "x": 355.82,
                    "y": 392.96,
                    "w": 6.91,
                    "t": 0.421
                  },
                  {
                    "x": 355.4,
                    "y": 393.98,
                    "w": 6.88,
                    "t": 0.422
                  },
                  {
                    "x": 354.97,
                    "y": 394.99,
                    "w": 6.85,
                    "t": 0.423
                  },
                  {
                    "x": 354.53,
                    "y": 396,
                    "w": 6.82,
                    "t": 0.423
                  },
                  {
                    "x": 354.07,
                    "y": 397,
                    "w": 6.8,
                    "t": 0.424
                  },
                  {
                    "x": 353.61,
                    "y": 398,
                    "w": 6.78,
                    "t": 0.425
                  },
                  {
                    "x": 353.14,
                    "y": 398.99,
                    "w": 6.76,
                    "t": 0.426
                  },
                  {
                    "x": 352.64,
                    "y": 399.98,
                    "w": 6.74,
                    "t": 0.426
                  },
                  {
                    "x": 352.15,
                    "y": 400.96,
                    "w": 6.73,
                    "t": 0.427
                  },
                  {
                    "x": 351.63,
                    "y": 401.93,
                    "w": 6.72,
                    "t": 0.428
                  },
                  {
                    "x": 351.1,
                    "y": 402.89,
                    "w": 6.72,
                    "t": 0.428
                  },
                  {
                    "x": 350.56,
                    "y": 403.85,
                    "w": 6.72,
                    "t": 0.429
                  },
                  {
                    "x": 350,
                    "y": 404.8,
                    "w": 6.73,
                    "t": 0.43
                  },
                  {
                    "x": 349.44,
                    "y": 405.75,
                    "w": 6.74,
                    "t": 0.43
                  },
                  {
                    "x": 348.85,
                    "y": 406.67,
                    "w": 6.75,
                    "t": 0.431
                  },
                  {
                    "x": 348.26,
                    "y": 407.6,
                    "w": 6.76,
                    "t": 0.432
                  },
                  {
                    "x": 347.64,
                    "y": 408.51,
                    "w": 6.77,
                    "t": 0.433
                  },
                  {
                    "x": 347.01,
                    "y": 409.41,
                    "w": 6.79,
                    "t": 0.433
                  },
                  {
                    "x": 346.39,
                    "y": 410.32,
                    "w": 6.8,
                    "t": 0.434
                  },
                  {
                    "x": 345.73,
                    "y": 411.2,
                    "w": 6.81,
                    "t": 0.435
                  },
                  {
                    "x": 345.07,
                    "y": 412.08,
                    "w": 6.83,
                    "t": 0.436
                  },
                  {
                    "x": 344.39,
                    "y": 412.95,
                    "w": 6.84,
                    "t": 0.436
                  },
                  {
                    "x": 343.71,
                    "y": 413.81,
                    "w": 6.85,
                    "t": 0.437
                  },
                  {
                    "x": 343.02,
                    "y": 414.66,
                    "w": 6.86,
                    "t": 0.438
                  },
                  {
                    "x": 342.31,
                    "y": 415.5,
                    "w": 6.86,
                    "t": 0.438
                  },
                  {
                    "x": 341.59,
                    "y": 416.34,
                    "w": 6.86,
                    "t": 0.439
                  },
                  {
                    "x": 340.87,
                    "y": 417.17,
                    "w": 6.86,
                    "t": 0.44
                  },
                  {
                    "x": 340.13,
                    "y": 417.98,
                    "w": 6.86,
                    "t": 0.44
                  },
                  {
                    "x": 339.39,
                    "y": 418.8,
                    "w": 6.85,
                    "t": 0.441
                  },
                  {
                    "x": 338.63,
                    "y": 419.6,
                    "w": 6.84,
                    "t": 0.442
                  },
                  {
                    "x": 337.87,
                    "y": 420.39,
                    "w": 6.84,
                    "t": 0.442
                  },
                  {
                    "x": 337.11,
                    "y": 421.18,
                    "w": 6.83,
                    "t": 0.443
                  },
                  {
                    "x": 336.32,
                    "y": 421.95,
                    "w": 6.81,
                    "t": 0.444
                  },
                  {
                    "x": 335.54,
                    "y": 422.72,
                    "w": 6.81,
                    "t": 0.445
                  },
                  {
                    "x": 334.74,
                    "y": 423.48,
                    "w": 6.8,
                    "t": 0.445
                  },
                  {
                    "x": 333.94,
                    "y": 424.23,
                    "w": 6.8,
                    "t": 0.446
                  },
                  {
                    "x": 333.13,
                    "y": 424.98,
                    "w": 6.79,
                    "t": 0.447
                  },
                  {
                    "x": 332.32,
                    "y": 425.72,
                    "w": 6.79,
                    "t": 0.447
                  },
                  {
                    "x": 331.49,
                    "y": 426.45,
                    "w": 6.8,
                    "t": 0.448
                  },
                  {
                    "x": 330.67,
                    "y": 427.17,
                    "w": 6.81,
                    "t": 0.449
                  },
                  {
                    "x": 329.83,
                    "y": 427.88,
                    "w": 6.82,
                    "t": 0.449
                  },
                  {
                    "x": 328.98,
                    "y": 428.59,
                    "w": 6.84,
                    "t": 0.45
                  },
                  {
                    "x": 328.14,
                    "y": 429.3,
                    "w": 6.85,
                    "t": 0.451
                  },
                  {
                    "x": 327.28,
                    "y": 429.98,
                    "w": 6.87,
                    "t": 0.451
                  },
                  {
                    "x": 326.42,
                    "y": 430.67,
                    "w": 6.89,
                    "t": 0.452
                  },
                  {
                    "x": 325.56,
                    "y": 431.35,
                    "w": 6.91,
                    "t": 0.453
                  },
                  {
                    "x": 324.69,
                    "y": 432.02,
                    "w": 6.94,
                    "t": 0.453
                  },
                  {
                    "x": 323.81,
                    "y": 432.69,
                    "w": 6.96,
                    "t": 0.454
                  },
                  {
                    "x": 322.93,
                    "y": 433.35,
                    "w": 6.98,
                    "t": 0.455
                  },
                  {
                    "x": 322.04,
                    "y": 433.99,
                    "w": 7.01,
                    "t": 0.455
                  },
                  {
                    "x": 321.15,
                    "y": 434.64,
                    "w": 7.04,
                    "t": 0.456
                  },
                  {
                    "x": 320.25,
                    "y": 435.28,
                    "w": 7.06,
                    "t": 0.457
                  },
                  {
                    "x": 319.35,
                    "y": 435.91,
                    "w": 7.09,
                    "t": 0.457
                  },
                  {
                    "x": 318.45,
                    "y": 436.54,
                    "w": 7.12,
                    "t": 0.458
                  },
                  {
                    "x": 317.54,
                    "y": 437.15,
                    "w": 7.14,
                    "t": 0.459
                  },
                  {
                    "x": 316.62,
                    "y": 437.76,
                    "w": 7.18,
                    "t": 0.459
                  },
                  {
                    "x": 315.71,
                    "y": 438.37,
                    "w": 7.21,
                    "t": 0.46
                  },
                  {
                    "x": 314.78,
                    "y": 438.96,
                    "w": 7.23,
                    "t": 0.461
                  },
                  {
                    "x": 313.85,
                    "y": 439.56,
                    "w": 7.27,
                    "t": 0.461
                  },
                  {
                    "x": 312.93,
                    "y": 440.15,
                    "w": 7.3,
                    "t": 0.462
                  },
                  {
                    "x": 311.99,
                    "y": 440.72,
                    "w": 7.33,
                    "t": 0.463
                  },
                  {
                    "x": 311.05,
                    "y": 441.3,
                    "w": 7.37,
                    "t": 0.463
                  },
                  {
                    "x": 310.11,
                    "y": 441.87,
                    "w": 7.4,
                    "t": 0.464
                  },
                  {
                    "x": 309.16,
                    "y": 442.43,
                    "w": 7.44,
                    "t": 0.464
                  },
                  {
                    "x": 308.21,
                    "y": 442.99,
                    "w": 7.48,
                    "t": 0.465
                  },
                  {
                    "x": 307.26,
                    "y": 443.54,
                    "w": 7.51,
                    "t": 0.466
                  },
                  {
                    "x": 306.3,
                    "y": 444.08,
                    "w": 7.55,
                    "t": 0.466
                  },
                  {
                    "x": 305.35,
                    "y": 444.62,
                    "w": 7.59,
                    "t": 0.467
                  },
                  {
                    "x": 304.38,
                    "y": 445.15,
                    "w": 7.63,
                    "t": 0.468
                  },
                  {
                    "x": 303.42,
                    "y": 445.68,
                    "w": 7.67,
                    "t": 0.468
                  },
                  {
                    "x": 302.45,
                    "y": 446.2,
                    "w": 7.71,
                    "t": 0.469
                  },
                  {
                    "x": 301.48,
                    "y": 446.71,
                    "w": 7.74,
                    "t": 0.47
                  },
                  {
                    "x": 300.5,
                    "y": 447.22,
                    "w": 7.78,
                    "t": 0.47
                  },
                  {
                    "x": 299.53,
                    "y": 447.73,
                    "w": 7.81,
                    "t": 0.471
                  },
                  {
                    "x": 298.55,
                    "y": 448.23,
                    "w": 7.85,
                    "t": 0.472
                  },
                  {
                    "x": 297.56,
                    "y": 448.72,
                    "w": 7.88,
                    "t": 0.472
                  },
                  {
                    "x": 296.58,
                    "y": 449.21,
                    "w": 7.91,
                    "t": 0.473
                  },
                  {
                    "x": 295.59,
                    "y": 449.69,
                    "w": 7.94,
                    "t": 0.474
                  },
                  {
                    "x": 294.6,
                    "y": 450.17,
                    "w": 7.98,
                    "t": 0.474
                  },
                  {
                    "x": 293.6,
                    "y": 450.64,
                    "w": 8.01,
                    "t": 0.475
                  },
                  {
                    "x": 292.61,
                    "y": 451.11,
                    "w": 8.03,
                    "t": 0.475
                  },
                  {
                    "x": 291.61,
                    "y": 451.57,
                    "w": 8.07,
                    "t": 0.476
                  },
                  {
                    "x": 290.61,
                    "y": 452.03,
                    "w": 8.09,
                    "t": 0.477
                  },
                  {
                    "x": 289.6,
                    "y": 452.47,
                    "w": 8.12,
                    "t": 0.477
                  },
                  {
                    "x": 288.6,
                    "y": 452.92,
                    "w": 8.16,
                    "t": 0.478
                  },
                  {
                    "x": 287.59,
                    "y": 453.36,
                    "w": 8.18,
                    "t": 0.479
                  },
                  {
                    "x": 286.58,
                    "y": 453.79,
                    "w": 8.21,
                    "t": 0.479
                  },
                  {
                    "x": 285.57,
                    "y": 454.22,
                    "w": 8.25,
                    "t": 0.48
                  },
                  {
                    "x": 284.55,
                    "y": 454.65,
                    "w": 8.28,
                    "t": 0.481
                  },
                  {
                    "x": 283.53,
                    "y": 455.06,
                    "w": 8.3,
                    "t": 0.481
                  },
                  {
                    "x": 282.51,
                    "y": 455.48,
                    "w": 8.34,
                    "t": 0.482
                  },
                  {
                    "x": 281.49,
                    "y": 455.89,
                    "w": 8.37,
                    "t": 0.483
                  },
                  {
                    "x": 280.47,
                    "y": 456.29,
                    "w": 8.4,
                    "t": 0.483
                  },
                  {
                    "x": 279.44,
                    "y": 456.69,
                    "w": 8.43,
                    "t": 0.484
                  },
                  {
                    "x": 278.42,
                    "y": 457.08,
                    "w": 8.46,
                    "t": 0.485
                  },
                  {
                    "x": 277.39,
                    "y": 457.47,
                    "w": 8.48,
                    "t": 0.485
                  },
                  {
                    "x": 276.36,
                    "y": 457.85,
                    "w": 8.52,
                    "t": 0.486
                  },
                  {
                    "x": 275.32,
                    "y": 458.23,
                    "w": 8.54,
                    "t": 0.487
                  },
                  {
                    "x": 274.29,
                    "y": 458.6,
                    "w": 8.56,
                    "t": 0.487
                  },
                  {
                    "x": 273.25,
                    "y": 458.97,
                    "w": 8.59,
                    "t": 0.488
                  },
                  {
                    "x": 272.21,
                    "y": 459.33,
                    "w": 8.6,
                    "t": 0.489
                  },
                  {
                    "x": 271.17,
                    "y": 459.69,
                    "w": 8.63,
                    "t": 0.489
                  },
                  {
                    "x": 270.13,
                    "y": 460.04,
                    "w": 8.65,
                    "t": 0.49
                  },
                  {
                    "x": 269.09,
                    "y": 460.38,
                    "w": 8.66,
                    "t": 0.49
                  },
                  {
                    "x": 268.04,
                    "y": 460.72,
                    "w": 8.68,
                    "t": 0.491
                  },
                  {
                    "x": 266.99,
                    "y": 461.06,
                    "w": 8.7,
                    "t": 0.492
                  },
                  {
                    "x": 265.94,
                    "y": 461.39,
                    "w": 8.71,
                    "t": 0.492
                  },
                  {
                    "x": 264.89,
                    "y": 461.71,
                    "w": 8.74,
                    "t": 0.493
                  },
                  {
                    "x": 263.84,
                    "y": 462.04,
                    "w": 8.75,
                    "t": 0.494
                  },
                  {
                    "x": 262.78,
                    "y": 462.35,
                    "w": 8.77,
                    "t": 0.494
                  },
                  {
                    "x": 261.73,
                    "y": 462.66,
                    "w": 8.8,
                    "t": 0.495
                  },
                  {
                    "x": 260.67,
                    "y": 462.96,
                    "w": 8.81,
                    "t": 0.496
                  },
                  {
                    "x": 259.61,
                    "y": 463.26,
                    "w": 8.83,
                    "t": 0.496
                  },
                  {
                    "x": 258.55,
                    "y": 463.55,
                    "w": 8.85,
                    "t": 0.497
                  },
                  {
                    "x": 257.49,
                    "y": 463.84,
                    "w": 8.85,
                    "t": 0.498
                  },
                  {
                    "x": 256.43,
                    "y": 464.12,
                    "w": 8.87,
                    "t": 0.498
                  },
                  {
                    "x": 255.36,
                    "y": 464.4,
                    "w": 8.87,
                    "t": 0.499
                  },
                  {
                    "x": 254.3,
                    "y": 464.66,
                    "w": 8.87,
                    "t": 0.5
                  },
                  {
                    "x": 253.23,
                    "y": 464.93,
                    "w": 8.87,
                    "t": 0.5
                  },
                  {
                    "x": 252.16,
                    "y": 465.19,
                    "w": 8.86,
                    "t": 0.501
                  },
                  {
                    "x": 251.09,
                    "y": 465.44,
                    "w": 8.84,
                    "t": 0.502
                  },
                  {
                    "x": 250.02,
                    "y": 465.68,
                    "w": 8.83,
                    "t": 0.503
                  },
                  {
                    "x": 248.94,
                    "y": 465.93,
                    "w": 8.8,
                    "t": 0.503
                  },
                  {
                    "x": 247.87,
                    "y": 466.16,
                    "w": 8.78,
                    "t": 0.504
                  },
                  {
                    "x": 246.79,
                    "y": 466.39,
                    "w": 8.75,
                    "t": 0.505
                  },
                  {
                    "x": 245.71,
                    "y": 466.61,
                    "w": 8.71,
                    "t": 0.505
                  },
                  {
                    "x": 244.63,
                    "y": 466.82,
                    "w": 8.69,
                    "t": 0.506
                  },
                  {
                    "x": 243.56,
                    "y": 467.04,
                    "w": 8.65,
                    "t": 0.507
                  },
                  {
                    "x": 242.47,
                    "y": 467.23,
                    "w": 8.61,
                    "t": 0.507
                  },
                  {
                    "x": 241.39,
                    "y": 467.43,
                    "w": 8.58,
                    "t": 0.508
                  },
                  {
                    "x": 240.31,
                    "y": 467.62,
                    "w": 8.53,
                    "t": 0.509
                  },
                  {
                    "x": 239.22,
                    "y": 467.8,
                    "w": 8.5,
                    "t": 0.509
                  },
                  {
                    "x": 238.14,
                    "y": 467.98,
                    "w": 8.46,
                    "t": 0.51
                  },
                  {
                    "x": 237.05,
                    "y": 468.14,
                    "w": 8.41,
                    "t": 0.511
                  },
                  {
                    "x": 235.96,
                    "y": 468.3,
                    "w": 8.37,
                    "t": 0.512
                  },
                  {
                    "x": 234.87,
                    "y": 468.45,
                    "w": 8.33,
                    "t": 0.512
                  },
                  {
                    "x": 233.78,
                    "y": 468.6,
                    "w": 8.28,
                    "t": 0.513
                  },
                  {
                    "x": 232.69,
                    "y": 468.74,
                    "w": 8.24,
                    "t": 0.514
                  },
                  {
                    "x": 231.6,
                    "y": 468.87,
                    "w": 8.19,
                    "t": 0.514
                  },
                  {
                    "x": 230.5,
                    "y": 468.99,
                    "w": 8.15,
                    "t": 0.515
                  },
                  {
                    "x": 229.41,
                    "y": 469.11,
                    "w": 8.09,
                    "t": 0.516
                  },
                  {
                    "x": 228.32,
                    "y": 469.21,
                    "w": 8.03,
                    "t": 0.516
                  },
                  {
                    "x": 227.22,
                    "y": 469.32,
                    "w": 7.98,
                    "t": 0.517
                  },
                  {
                    "x": 226.13,
                    "y": 469.42,
                    "w": 7.92,
                    "t": 0.518
                  },
                  {
                    "x": 225.03,
                    "y": 469.5,
                    "w": 7.86,
                    "t": 0.519
                  },
                  {
                    "x": 223.93,
                    "y": 469.59,
                    "w": 7.81,
                    "t": 0.519
                  },
                  {
                    "x": 222.84,
                    "y": 469.67,
                    "w": 7.75,
                    "t": 0.52
                  },
                  {
                    "x": 221.74,
                    "y": 469.73,
                    "w": 7.69,
                    "t": 0.521
                  },
                  {
                    "x": 220.64,
                    "y": 469.8,
                    "w": 7.64,
                    "t": 0.521
                  },
                  {
                    "x": 219.54,
                    "y": 469.86,
                    "w": 7.58,
                    "t": 0.522
                  },
                  {
                    "x": 218.44,
                    "y": 469.91,
                    "w": 7.53,
                    "t": 0.523
                  },
                  {
                    "x": 217.34,
                    "y": 469.96,
                    "w": 7.48,
                    "t": 0.523
                  },
                  {
                    "x": 216.24,
                    "y": 470,
                    "w": 7.43,
                    "t": 0.524
                  },
                  {
                    "x": 215.14,
                    "y": 470.03,
                    "w": 7.4,
                    "t": 0.525
                  },
                  {
                    "x": 214.05,
                    "y": 470.07,
                    "w": 7.35,
                    "t": 0.526
                  },
                  {
                    "x": 212.95,
                    "y": 470.08,
                    "w": 7.3,
                    "t": 0.526
                  },
                  {
                    "x": 211.85,
                    "y": 470.1,
                    "w": 7.27,
                    "t": 0.527
                  },
                  {
                    "x": 210.75,
                    "y": 470.12,
                    "w": 7.22,
                    "t": 0.528
                  },
                  {
                    "x": 209.65,
                    "y": 470.12,
                    "w": 7.18,
                    "t": 0.528
                  },
                  {
                    "x": 208.55,
                    "y": 470.12,
                    "w": 7.15,
                    "t": 0.529
                  },
                  {
                    "x": 207.45,
                    "y": 470.11,
                    "w": 7.11,
                    "t": 0.53
                  },
                  {
                    "x": 206.35,
                    "y": 470.1,
                    "w": 7.07,
                    "t": 0.531
                  },
                  {
                    "x": 205.25,
                    "y": 470.08,
                    "w": 7.04,
                    "t": 0.531
                  },
                  {
                    "x": 204.15,
                    "y": 470.06,
                    "w": 7,
                    "t": 0.532
                  },
                  {
                    "x": 203.05,
                    "y": 470.03,
                    "w": 6.96,
                    "t": 0.533
                  },
                  {
                    "x": 201.95,
                    "y": 469.99,
                    "w": 6.93,
                    "t": 0.533
                  },
                  {
                    "x": 200.85,
                    "y": 469.96,
                    "w": 6.89,
                    "t": 0.534
                  },
                  {
                    "x": 199.75,
                    "y": 469.91,
                    "w": 6.85,
                    "t": 0.535
                  },
                  {
                    "x": 198.65,
                    "y": 469.86,
                    "w": 6.82,
                    "t": 0.535
                  },
                  {
                    "x": 197.55,
                    "y": 469.8,
                    "w": 6.78,
                    "t": 0.536
                  },
                  {
                    "x": 196.45,
                    "y": 469.73,
                    "w": 6.75,
                    "t": 0.537
                  },
                  {
                    "x": 195.36,
                    "y": 469.67,
                    "w": 6.73,
                    "t": 0.538
                  },
                  {
                    "x": 194.26,
                    "y": 469.59,
                    "w": 6.7,
                    "t": 0.538
                  },
                  {
                    "x": 193.16,
                    "y": 469.51,
                    "w": 6.68,
                    "t": 0.539
                  },
                  {
                    "x": 192.06,
                    "y": 469.43,
                    "w": 6.67,
                    "t": 0.54
                  },
                  {
                    "x": 190.97,
                    "y": 469.34,
                    "w": 6.65,
                    "t": 0.54
                  },
                  {
                    "x": 189.87,
                    "y": 469.24,
                    "w": 6.64,
                    "t": 0.541
                  },
                  {
                    "x": 188.78,
                    "y": 469.14,
                    "w": 6.63,
                    "t": 0.542
                  },
                  {
                    "x": 187.68,
                    "y": 469.03,
                    "w": 6.61,
                    "t": 0.543
                  },
                  {
                    "x": 186.59,
                    "y": 468.91,
                    "w": 6.6,
                    "t": 0.543
                  },
                  {
                    "x": 185.49,
                    "y": 468.8,
                    "w": 6.58,
                    "t": 0.544
                  },
                  {
                    "x": 184.4,
                    "y": 468.67,
                    "w": 6.56,
                    "t": 0.545
                  },
                  {
                    "x": 183.31,
                    "y": 468.53,
                    "w": 6.54,
                    "t": 0.545
                  },
                  {
                    "x": 182.22,
                    "y": 468.4,
                    "w": 6.52,
                    "t": 0.546
                  },
                  {
                    "x": 181.13,
                    "y": 468.26,
                    "w": 6.48,
                    "t": 0.547
                  },
                  {
                    "x": 180.04,
                    "y": 468.1,
                    "w": 6.46,
                    "t": 0.548
                  },
                  {
                    "x": 178.95,
                    "y": 467.95,
                    "w": 6.42,
                    "t": 0.548
                  },
                  {
                    "x": 177.86,
                    "y": 467.79,
                    "w": 6.38,
                    "t": 0.549
                  },
                  {
                    "x": 176.77,
                    "y": 467.62,
                    "w": 6.35,
                    "t": 0.55
                  },
                  {
                    "x": 175.69,
                    "y": 467.45,
                    "w": 6.3,
                    "t": 0.55
                  },
                  {
                    "x": 174.6,
                    "y": 467.27,
                    "w": 6.25,
                    "t": 0.551
                  },
                  {
                    "x": 173.52,
                    "y": 467.08,
                    "w": 6.22,
                    "t": 0.552
                  },
                  {
                    "x": 172.44,
                    "y": 466.89,
                    "w": 6.17,
                    "t": 0.553
                  },
                  {
                    "x": 171.35,
                    "y": 466.69,
                    "w": 6.12,
                    "t": 0.553
                  },
                  {
                    "x": 170.27,
                    "y": 466.48,
                    "w": 6.09,
                    "t": 0.554
                  },
                  {
                    "x": 169.19,
                    "y": 466.27,
                    "w": 6.05,
                    "t": 0.555
                  },
                  {
                    "x": 168.12,
                    "y": 466.05,
                    "w": 6,
                    "t": 0.556
                  },
                  {
                    "x": 167.04,
                    "y": 465.82,
                    "w": 5.97,
                    "t": 0.556
                  },
                  {
                    "x": 165.96,
                    "y": 465.6,
                    "w": 5.93,
                    "t": 0.557
                  },
                  {
                    "x": 164.89,
                    "y": 465.35,
                    "w": 5.89,
                    "t": 0.558
                  },
                  {
                    "x": 163.82,
                    "y": 465.11,
                    "w": 5.88,
                    "t": 0.559
                  },
                  {
                    "x": 162.75,
                    "y": 464.86,
                    "w": 5.85,
                    "t": 0.559
                  },
                  {
                    "x": 161.68,
                    "y": 464.6,
                    "w": 5.81,
                    "t": 0.56
                  },
                  {
                    "x": 160.61,
                    "y": 464.33,
                    "w": 5.8,
                    "t": 0.561
                  },
                  {
                    "x": 159.55,
                    "y": 464.06,
                    "w": 5.76,
                    "t": 0.562
                  },
                  {
                    "x": 158.48,
                    "y": 463.77,
                    "w": 5.72,
                    "t": 0.562
                  },
                  {
                    "x": 157.42,
                    "y": 463.49,
                    "w": 5.7,
                    "t": 0.563
                  },
                  {
                    "x": 156.36,
                    "y": 463.19,
                    "w": 5.66,
                    "t": 0.564
                  },
                  {
                    "x": 155.31,
                    "y": 462.88,
                    "w": 5.62,
                    "t": 0.565
                  },
                  {
                    "x": 154.25,
                    "y": 462.58,
                    "w": 5.6,
                    "t": 0.565
                  },
                  {
                    "x": 153.2,
                    "y": 462.26,
                    "w": 5.56,
                    "t": 0.566
                  },
                  {
                    "x": 152.15,
                    "y": 461.93,
                    "w": 5.53,
                    "t": 0.567
                  },
                  {
                    "x": 151.1,
                    "y": 461.59,
                    "w": 5.5,
                    "t": 0.568
                  },
                  {
                    "x": 150.06,
                    "y": 461.25,
                    "w": 5.46,
                    "t": 0.568
                  },
                  {
                    "x": 149.01,
                    "y": 460.89,
                    "w": 5.45,
                    "t": 0.569
                  },
                  {
                    "x": 147.97,
                    "y": 460.54,
                    "w": 5.42,
                    "t": 0.57
                  },
                  {
                    "x": 146.94,
                    "y": 460.17,
                    "w": 5.38,
                    "t": 0.571
                  },
                  {
                    "x": 145.91,
                    "y": 459.79,
                    "w": 5.37,
                    "t": 0.572
                  },
                  {
                    "x": 144.87,
                    "y": 459.41,
                    "w": 5.34,
                    "t": 0.572
                  },
                  {
                    "x": 143.85,
                    "y": 459,
                    "w": 5.31,
                    "t": 0.573
                  },
                  {
                    "x": 142.83,
                    "y": 458.6,
                    "w": 5.31,
                    "t": 0.574
                  },
                  {
                    "x": 141.81,
                    "y": 458.19,
                    "w": 5.27,
                    "t": 0.575
                  },
                  {
                    "x": 140.79,
                    "y": 457.76,
                    "w": 5.25,
                    "t": 0.576
                  },
                  {
                    "x": 139.78,
                    "y": 457.33,
                    "w": 5.24,
                    "t": 0.576
                  },
                  {
                    "x": 138.77,
                    "y": 456.89,
                    "w": 5.21,
                    "t": 0.577
                  },
                  {
                    "x": 137.77,
                    "y": 456.43,
                    "w": 5.2,
                    "t": 0.578
                  },
                  {
                    "x": 136.77,
                    "y": 455.97,
                    "w": 5.17,
                    "t": 0.579
                  },
                  {
                    "x": 135.78,
                    "y": 455.49,
                    "w": 5.14,
                    "t": 0.58
                  },
                  {
                    "x": 134.8,
                    "y": 455.01,
                    "w": 5.13,
                    "t": 0.58
                  },
                  {
                    "x": 133.81,
                    "y": 454.52,
                    "w": 5.1,
                    "t": 0.581
                  },
                  {
                    "x": 132.84,
                    "y": 454,
                    "w": 5.07,
                    "t": 0.582
                  },
                  {
                    "x": 131.87,
                    "y": 453.49,
                    "w": 5.05,
                    "t": 0.583
                  },
                  {
                    "x": 130.9,
                    "y": 452.96,
                    "w": 5.01,
                    "t": 0.584
                  },
                  {
                    "x": 129.95,
                    "y": 452.41,
                    "w": 5,
                    "t": 0.585
                  },
                  {
                    "x": 128.99,
                    "y": 451.87,
                    "w": 4.96,
                    "t": 0.585
                  },
                  {
                    "x": 128.05,
                    "y": 451.29,
                    "w": 4.92,
                    "t": 0.586
                  },
                  {
                    "x": 127.12,
                    "y": 450.72,
                    "w": 4.91,
                    "t": 0.587
                  },
                  {
                    "x": 126.19,
                    "y": 450.13,
                    "w": 4.87,
                    "t": 0.588
                  },
                  {
                    "x": 125.27,
                    "y": 449.52,
                    "w": 4.86,
                    "t": 0.589
                  },
                  {
                    "x": 124.35,
                    "y": 448.92,
                    "w": 4.82,
                    "t": 0.59
                  },
                  {
                    "x": 123.46,
                    "y": 448.28,
                    "w": 4.85,
                    "t": 0.591
                  },
                  {
                    "x": 122.56,
                    "y": 447.64,
                    "w": 4.91,
                    "t": 0.591
                  },
                  {
                    "x": 121.68,
                    "y": 446.98,
                    "w": 5.01,
                    "t": 0.592
                  },
                  {
                    "x": 120.81,
                    "y": 446.31,
                    "w": 5.07,
                    "t": 0.593
                  },
                  {
                    "x": 119.94,
                    "y": 445.63,
                    "w": 5.17,
                    "t": 0.594
                  },
                  {
                    "x": 119.1,
                    "y": 444.92,
                    "w": 5.26,
                    "t": 0.595
                  },
                  {
                    "x": 118.26,
                    "y": 444.22,
                    "w": 5.34,
                    "t": 0.596
                  },
                  {
                    "x": 117.44,
                    "y": 443.49,
                    "w": 5.44,
                    "t": 0.597
                  },
                  {
                    "x": 116.62,
                    "y": 442.74,
                    "w": 5.51,
                    "t": 0.598
                  },
                  {
                    "x": 115.82,
                    "y": 441.99,
                    "w": 5.6,
                    "t": 0.599
                  },
                  {
                    "x": 115.04,
                    "y": 441.22,
                    "w": 5.66,
                    "t": 0.599
                  },
                  {
                    "x": 114.26,
                    "y": 440.44,
                    "w": 5.75,
                    "t": 0.6
                  },
                  {
                    "x": 113.51,
                    "y": 439.64,
                    "w": 5.84,
                    "t": 0.601
                  },
                  {
                    "x": 112.75,
                    "y": 438.84,
                    "w": 5.9,
                    "t": 0.602
                  },
                  {
                    "x": 112.02,
                    "y": 438.02,
                    "w": 5.99,
                    "t": 0.603
                  },
                  {
                    "x": 111.3,
                    "y": 437.19,
                    "w": 6.05,
                    "t": 0.604
                  },
                  {
                    "x": 110.58,
                    "y": 436.36,
                    "w": 6.13,
                    "t": 0.605
                  },
                  {
                    "x": 109.88,
                    "y": 435.51,
                    "w": 6.21,
                    "t": 0.606
                  },
                  {
                    "x": 109.19,
                    "y": 434.65,
                    "w": 6.27,
                    "t": 0.606
                  },
                  {
                    "x": 108.51,
                    "y": 433.78,
                    "w": 6.35,
                    "t": 0.607
                  },
                  {
                    "x": 107.85,
                    "y": 432.91,
                    "w": 6.4,
                    "t": 0.608
                  },
                  {
                    "x": 107.19,
                    "y": 432.03,
                    "w": 6.48,
                    "t": 0.609
                  },
                  {
                    "x": 106.55,
                    "y": 431.13,
                    "w": 6.54,
                    "t": 0.61
                  },
                  {
                    "x": 105.91,
                    "y": 430.24,
                    "w": 6.6,
                    "t": 0.611
                  },
                  {
                    "x": 105.29,
                    "y": 429.33,
                    "w": 6.67,
                    "t": 0.612
                  },
                  {
                    "x": 104.67,
                    "y": 428.42,
                    "w": 6.72,
                    "t": 0.612
                  },
                  {
                    "x": 104.06,
                    "y": 427.5,
                    "w": 6.79,
                    "t": 0.613
                  },
                  {
                    "x": 103.48,
                    "y": 426.57,
                    "w": 6.86,
                    "t": 0.614
                  },
                  {
                    "x": 102.89,
                    "y": 425.64,
                    "w": 6.91,
                    "t": 0.615
                  },
                  {
                    "x": 102.31,
                    "y": 424.71,
                    "w": 6.98,
                    "t": 0.616
                  },
                  {
                    "x": 101.75,
                    "y": 423.76,
                    "w": 7.03,
                    "t": 0.617
                  },
                  {
                    "x": 101.19,
                    "y": 422.81,
                    "w": 7.1,
                    "t": 0.617
                  },
                  {
                    "x": 100.65,
                    "y": 421.86,
                    "w": 7.17,
                    "t": 0.618
                  },
                  {
                    "x": 100.11,
                    "y": 420.9,
                    "w": 7.21,
                    "t": 0.619
                  },
                  {
                    "x": 99.57,
                    "y": 419.94,
                    "w": 7.28,
                    "t": 0.62
                  },
                  {
                    "x": 99.06,
                    "y": 418.97,
                    "w": 7.34,
                    "t": 0.621
                  },
                  {
                    "x": 98.54,
                    "y": 417.99,
                    "w": 7.38,
                    "t": 0.622
                  },
                  {
                    "x": 98.04,
                    "y": 417.02,
                    "w": 7.45,
                    "t": 0.622
                  },
                  {
                    "x": 97.54,
                    "y": 416.03,
                    "w": 7.49,
                    "t": 0.623
                  },
                  {
                    "x": 97.05,
                    "y": 415.05,
                    "w": 7.54,
                    "t": 0.624
                  },
                  {
                    "x": 96.57,
                    "y": 414.06,
                    "w": 7.59,
                    "t": 0.625
                  },
                  {
                    "x": 96.1,
                    "y": 413.07,
                    "w": 7.62,
                    "t": 0.626
                  },
                  {
                    "x": 95.63,
                    "y": 412.07,
                    "w": 7.67,
                    "t": 0.626
                  },
                  {
                    "x": 95.18,
                    "y": 411.07,
                    "w": 7.71,
                    "t": 0.627
                  },
                  {
                    "x": 94.73,
                    "y": 410.07,
                    "w": 7.73,
                    "t": 0.628
                  },
                  {
                    "x": 94.28,
                    "y": 409.06,
                    "w": 7.77,
                    "t": 0.629
                  },
                  {
                    "x": 93.85,
                    "y": 408.05,
                    "w": 7.8,
                    "t": 0.63
                  },
                  {
                    "x": 93.41,
                    "y": 407.04,
                    "w": 7.82,
                    "t": 0.631
                  },
                  {
                    "x": 92.99,
                    "y": 406.02,
                    "w": 7.86,
                    "t": 0.631
                  },
                  {
                    "x": 92.58,
                    "y": 405,
                    "w": 7.88,
                    "t": 0.632
                  },
                  {
                    "x": 92.16,
                    "y": 403.98,
                    "w": 7.9,
                    "t": 0.633
                  },
                  {
                    "x": 91.76,
                    "y": 402.96,
                    "w": 7.93,
                    "t": 0.634
                  },
                  {
                    "x": 91.37,
                    "y": 401.93,
                    "w": 7.94,
                    "t": 0.635
                  },
                  {
                    "x": 90.97,
                    "y": 400.91,
                    "w": 7.97,
                    "t": 0.635
                  },
                  {
                    "x": 90.59,
                    "y": 399.88,
                    "w": 8,
                    "t": 0.636
                  },
                  {
                    "x": 90.21,
                    "y": 398.84,
                    "w": 8.01,
                    "t": 0.637
                  },
                  {
                    "x": 89.84,
                    "y": 397.81,
                    "w": 8.03,
                    "t": 0.638
                  },
                  {
                    "x": 89.48,
                    "y": 396.77,
                    "w": 8.06,
                    "t": 0.639
                  },
                  {
                    "x": 89.12,
                    "y": 395.73,
                    "w": 8.06,
                    "t": 0.639
                  },
                  {
                    "x": 88.76,
                    "y": 394.69,
                    "w": 8.08,
                    "t": 0.64
                  },
                  {
                    "x": 88.41,
                    "y": 393.65,
                    "w": 8.09,
                    "t": 0.641
                  },
                  {
                    "x": 88.07,
                    "y": 392.6,
                    "w": 8.07,
                    "t": 0.642
                  },
                  {
                    "x": 87.73,
                    "y": 391.55,
                    "w": 8.07,
                    "t": 0.643
                  },
                  {
                    "x": 87.4,
                    "y": 390.5,
                    "w": 8.07,
                    "t": 0.643
                  },
                  {
                    "x": 87.07,
                    "y": 389.45,
                    "w": 8.04,
                    "t": 0.644
                  },
                  {
                    "x": 86.75,
                    "y": 388.4,
                    "w": 8.03,
                    "t": 0.645
                  },
                  {
                    "x": 86.44,
                    "y": 387.35,
                    "w": 8.02,
                    "t": 0.646
                  },
                  {
                    "x": 86.13,
                    "y": 386.29,
                    "w": 8,
                    "t": 0.647
                  },
                  {
                    "x": 85.82,
                    "y": 385.24,
                    "w": 7.99,
                    "t": 0.647
                  },
                  {
                    "x": 85.52,
                    "y": 384.18,
                    "w": 7.99,
                    "t": 0.648
                  },
                  {
                    "x": 85.23,
                    "y": 383.12,
                    "w": 7.97,
                    "t": 0.649
                  },
                  {
                    "x": 84.93,
                    "y": 382.06,
                    "w": 7.97,
                    "t": 0.65
                  },
                  {
                    "x": 84.65,
                    "y": 381,
                    "w": 7.97,
                    "t": 0.651
                  },
                  {
                    "x": 84.37,
                    "y": 379.93,
                    "w": 7.97,
                    "t": 0.652
                  },
                  {
                    "x": 84.09,
                    "y": 378.87,
                    "w": 7.98,
                    "t": 0.652
                  },
                  {
                    "x": 83.83,
                    "y": 377.8,
                    "w": 7.99,
                    "t": 0.653
                  },
                  {
                    "x": 83.56,
                    "y": 376.73,
                    "w": 7.99,
                    "t": 0.654
                  },
                  {
                    "x": 83.3,
                    "y": 375.67,
                    "w": 8,
                    "t": 0.655
                  },
                  {
                    "x": 83.04,
                    "y": 374.59,
                    "w": 8.01,
                    "t": 0.656
                  },
                  {
                    "x": 82.79,
                    "y": 373.52,
                    "w": 8.01,
                    "t": 0.656
                  },
                  {
                    "x": 82.54,
                    "y": 372.45,
                    "w": 8.03,
                    "t": 0.657
                  },
                  {
                    "x": 82.3,
                    "y": 371.38,
                    "w": 8.03,
                    "t": 0.658
                  },
                  {
                    "x": 82.06,
                    "y": 370.31,
                    "w": 8.04,
                    "t": 0.659
                  },
                  {
                    "x": 81.83,
                    "y": 369.23,
                    "w": 8.05,
                    "t": 0.66
                  },
                  {
                    "x": 81.6,
                    "y": 368.15,
                    "w": 8.05,
                    "t": 0.661
                  },
                  {
                    "x": 81.37,
                    "y": 367.08,
                    "w": 8.05,
                    "t": 0.661
                  },
                  {
                    "x": 81.15,
                    "y": 366,
                    "w": 8.06,
                    "t": 0.662
                  },
                  {
                    "x": 80.94,
                    "y": 364.92,
                    "w": 8.06,
                    "t": 0.663
                  },
                  {
                    "x": 80.73,
                    "y": 363.84,
                    "w": 8.06,
                    "t": 0.664
                  },
                  {
                    "x": 80.52,
                    "y": 362.76,
                    "w": 8.06,
                    "t": 0.665
                  },
                  {
                    "x": 80.32,
                    "y": 361.68,
                    "w": 8.06,
                    "t": 0.666
                  },
                  {
                    "x": 80.12,
                    "y": 360.6,
                    "w": 8.07,
                    "t": 0.666
                  },
                  {
                    "x": 79.92,
                    "y": 359.52,
                    "w": 8.09,
                    "t": 0.667
                  },
                  {
                    "x": 79.73,
                    "y": 358.43,
                    "w": 8.11,
                    "t": 0.668
                  },
                  {
                    "x": 79.55,
                    "y": 357.35,
                    "w": 8.12,
                    "t": 0.669
                  },
                  {
                    "x": 79.37,
                    "y": 356.26,
                    "w": 8.15,
                    "t": 0.67
                  },
                  {
                    "x": 79.19,
                    "y": 355.18,
                    "w": 8.17,
                    "t": 0.671
                  },
                  {
                    "x": 79.01,
                    "y": 354.09,
                    "w": 8.19,
                    "t": 0.672
                  },
                  {
                    "x": 78.85,
                    "y": 353,
                    "w": 8.22,
                    "t": 0.672
                  },
                  {
                    "x": 78.68,
                    "y": 351.92,
                    "w": 8.24,
                    "t": 0.673
                  },
                  {
                    "x": 78.52,
                    "y": 350.83,
                    "w": 8.26,
                    "t": 0.674
                  },
                  {
                    "x": 78.37,
                    "y": 349.74,
                    "w": 8.29,
                    "t": 0.675
                  },
                  {
                    "x": 78.21,
                    "y": 348.65,
                    "w": 8.3,
                    "t": 0.676
                  },
                  {
                    "x": 78.06,
                    "y": 347.56,
                    "w": 8.31,
                    "t": 0.677
                  },
                  {
                    "x": 77.92,
                    "y": 346.47,
                    "w": 8.32,
                    "t": 0.678
                  },
                  {
                    "x": 77.78,
                    "y": 345.38,
                    "w": 8.32,
                    "t": 0.679
                  },
                  {
                    "x": 77.64,
                    "y": 344.29,
                    "w": 8.33,
                    "t": 0.68
                  },
                  {
                    "x": 77.51,
                    "y": 343.2,
                    "w": 8.34,
                    "t": 0.68
                  },
                  {
                    "x": 77.39,
                    "y": 342.1,
                    "w": 8.34,
                    "t": 0.681
                  },
                  {
                    "x": 77.26,
                    "y": 341.01,
                    "w": 8.35,
                    "t": 0.682
                  },
                  {
                    "x": 77.14,
                    "y": 339.92,
                    "w": 8.36,
                    "t": 0.683
                  },
                  {
                    "x": 77.03,
                    "y": 338.82,
                    "w": 8.37,
                    "t": 0.684
                  },
                  {
                    "x": 76.92,
                    "y": 337.73,
                    "w": 8.38,
                    "t": 0.685
                  },
                  {
                    "x": 76.81,
                    "y": 336.63,
                    "w": 8.4,
                    "t": 0.686
                  },
                  {
                    "x": 76.71,
                    "y": 335.54,
                    "w": 8.41,
                    "t": 0.687
                  },
                  {
                    "x": 76.61,
                    "y": 334.44,
                    "w": 8.43,
                    "t": 0.688
                  },
                  {
                    "x": 76.52,
                    "y": 333.35,
                    "w": 8.44,
                    "t": 0.689
                  },
                  {
                    "x": 76.43,
                    "y": 332.25,
                    "w": 8.46,
                    "t": 0.69
                  },
                  {
                    "x": 76.34,
                    "y": 331.15,
                    "w": 8.48,
                    "t": 0.691
                  },
                  {
                    "x": 76.26,
                    "y": 330.06,
                    "w": 8.49,
                    "t": 0.692
                  },
                  {
                    "x": 76.18,
                    "y": 328.96,
                    "w": 8.52,
                    "t": 0.693
                  },
                  {
                    "x": 76.12,
                    "y": 327.86,
                    "w": 8.54,
                    "t": 0.694
                  },
                  {
                    "x": 76.05,
                    "y": 326.76,
                    "w": 8.56,
                    "t": 0.695
                  },
                  {
                    "x": 75.99,
                    "y": 325.66,
                    "w": 8.59,
                    "t": 0.696
                  },
                  {
                    "x": 75.94,
                    "y": 324.57,
                    "w": 8.62,
                    "t": 0.697
                  },
                  {
                    "x": 75.9,
                    "y": 323.47,
                    "w": 8.66,
                    "t": 0.698
                  },
                  {
                    "x": 75.88,
                    "y": 322.37,
                    "w": 8.7,
                    "t": 0.699
                  },
                  {
                    "x": 75.86,
                    "y": 321.27,
                    "w": 8.72,
                    "t": 0.7
                  },
                  {
                    "x": 75.85,
                    "y": 320.17,
                    "w": 8.77,
                    "t": 0.701
                  },
                  {
                    "x": 75.87,
                    "y": 319.07,
                    "w": 8.8,
                    "t": 0.702
                  },
                  {
                    "x": 75.88,
                    "y": 317.97,
                    "w": 8.83,
                    "t": 0.703
                  },
                  {
                    "x": 75.91,
                    "y": 316.87,
                    "w": 8.87,
                    "t": 0.704
                  },
                  {
                    "x": 75.96,
                    "y": 315.77,
                    "w": 8.89,
                    "t": 0.706
                  },
                  {
                    "x": 76,
                    "y": 314.67,
                    "w": 8.92,
                    "t": 0.707
                  },
                  {
                    "x": 76.06,
                    "y": 313.57,
                    "w": 8.96,
                    "t": 0.708
                  },
                  {
                    "x": 76.13,
                    "y": 312.47,
                    "w": 8.98,
                    "t": 0.709
                  },
                  {
                    "x": 76.19,
                    "y": 311.38,
                    "w": 9.02,
                    "t": 0.71
                  },
                  {
                    "x": 76.28,
                    "y": 310.28,
                    "w": 9.06,
                    "t": 0.711
                  },
                  {
                    "x": 76.37,
                    "y": 309.18,
                    "w": 9.07,
                    "t": 0.712
                  },
                  {
                    "x": 76.46,
                    "y": 308.09,
                    "w": 9.1,
                    "t": 0.713
                  },
                  {
                    "x": 76.57,
                    "y": 306.99,
                    "w": 9.12,
                    "t": 0.714
                  },
                  {
                    "x": 76.68,
                    "y": 305.9,
                    "w": 9.12,
                    "t": 0.716
                  },
                  {
                    "x": 76.8,
                    "y": 304.8,
                    "w": 9.13,
                    "t": 0.717
                  },
                  {
                    "x": 76.92,
                    "y": 303.71,
                    "w": 9.14,
                    "t": 0.718
                  },
                  {
                    "x": 77.05,
                    "y": 302.62,
                    "w": 9.14,
                    "t": 0.719
                  },
                  {
                    "x": 77.19,
                    "y": 301.53,
                    "w": 9.15,
                    "t": 0.72
                  },
                  {
                    "x": 77.33,
                    "y": 300.44,
                    "w": 9.15,
                    "t": 0.721
                  },
                  {
                    "x": 77.48,
                    "y": 299.35,
                    "w": 9.15,
                    "t": 0.722
                  },
                  {
                    "x": 77.63,
                    "y": 298.26,
                    "w": 9.16,
                    "t": 0.724
                  },
                  {
                    "x": 77.79,
                    "y": 297.17,
                    "w": 9.17,
                    "t": 0.725
                  },
                  {
                    "x": 77.96,
                    "y": 296.08,
                    "w": 9.18,
                    "t": 0.726
                  },
                  {
                    "x": 78.12,
                    "y": 294.99,
                    "w": 9.2,
                    "t": 0.727
                  },
                  {
                    "x": 78.3,
                    "y": 293.91,
                    "w": 9.22,
                    "t": 0.728
                  },
                  {
                    "x": 78.48,
                    "y": 292.82,
                    "w": 9.24,
                    "t": 0.729
                  },
                  {
                    "x": 78.66,
                    "y": 291.74,
                    "w": 9.27,
                    "t": 0.73
                  },
                  {
                    "x": 78.85,
                    "y": 290.65,
                    "w": 9.29,
                    "t": 0.732
                  },
                  {
                    "x": 79.04,
                    "y": 289.57,
                    "w": 9.31,
                    "t": 0.733
                  },
                  {
                    "x": 79.24,
                    "y": 288.49,
                    "w": 9.33,
                    "t": 0.734
                  },
                  {
                    "x": 79.44,
                    "y": 287.41,
                    "w": 9.35,
                    "t": 0.735
                  },
                  {
                    "x": 79.64,
                    "y": 286.33,
                    "w": 9.37,
                    "t": 0.736
                  },
                  {
                    "x": 79.85,
                    "y": 285.25,
                    "w": 9.39,
                    "t": 0.737
                  },
                  {
                    "x": 80.07,
                    "y": 284.17,
                    "w": 9.41,
                    "t": 0.739
                  },
                  {
                    "x": 80.28,
                    "y": 283.09,
                    "w": 9.42,
                    "t": 0.74
                  },
                  {
                    "x": 80.5,
                    "y": 282.01,
                    "w": 9.44,
                    "t": 0.741
                  },
                  {
                    "x": 80.72,
                    "y": 280.93,
                    "w": 9.46,
                    "t": 0.742
                  },
                  {
                    "x": 80.95,
                    "y": 279.86,
                    "w": 9.48,
                    "t": 0.743
                  },
                  {
                    "x": 81.18,
                    "y": 278.78,
                    "w": 9.49,
                    "t": 0.744
                  },
                  {
                    "x": 81.41,
                    "y": 277.71,
                    "w": 9.51,
                    "t": 0.746
                  },
                  {
                    "x": 81.65,
                    "y": 276.63,
                    "w": 9.52,
                    "t": 0.747
                  },
                  {
                    "x": 81.89,
                    "y": 275.56,
                    "w": 9.54,
                    "t": 0.748
                  },
                  {
                    "x": 82.13,
                    "y": 274.49,
                    "w": 9.55,
                    "t": 0.749
                  },
                  {
                    "x": 82.38,
                    "y": 273.41,
                    "w": 9.56,
                    "t": 0.75
                  },
                  {
                    "x": 82.62,
                    "y": 272.34,
                    "w": 9.57,
                    "t": 0.752
                  },
                  {
                    "x": 82.87,
                    "y": 271.27,
                    "w": 9.59,
                    "t": 0.753
                  },
                  {
                    "x": 83.13,
                    "y": 270.2,
                    "w": 9.6,
                    "t": 0.754
                  },
                  {
                    "x": 83.38,
                    "y": 269.13,
                    "w": 9.6,
                    "t": 0.755
                  },
                  {
                    "x": 83.64,
                    "y": 268.06,
                    "w": 9.62,
                    "t": 0.756
                  },
                  {
                    "x": 83.91,
                    "y": 266.99,
                    "w": 9.62,
                    "t": 0.758
                  },
                  {
                    "x": 84.17,
                    "y": 265.92,
                    "w": 9.63,
                    "t": 0.759
                  },
                  {
                    "x": 84.43,
                    "y": 264.86,
                    "w": 9.64,
                    "t": 0.76
                  },
                  {
                    "x": 84.7,
                    "y": 263.79,
                    "w": 9.65,
                    "t": 0.761
                  },
                  {
                    "x": 84.97,
                    "y": 262.72,
                    "w": 9.66,
                    "t": 0.763
                  },
                  {
                    "x": 85.25,
                    "y": 261.66,
                    "w": 9.67,
                    "t": 0.764
                  },
                  {
                    "x": 85.52,
                    "y": 260.59,
                    "w": 9.68,
                    "t": 0.765
                  },
                  {
                    "x": 85.8,
                    "y": 259.53,
                    "w": 9.69,
                    "t": 0.766
                  },
                  {
                    "x": 86.08,
                    "y": 258.47,
                    "w": 9.71,
                    "t": 0.767
                  },
                  {
                    "x": 86.36,
                    "y": 257.4,
                    "w": 9.72,
                    "t": 0.769
                  },
                  {
                    "x": 86.64,
                    "y": 256.34,
                    "w": 9.74,
                    "t": 0.77
                  },
                  {
                    "x": 86.93,
                    "y": 255.28,
                    "w": 9.77,
                    "t": 0.771
                  },
                  {
                    "x": 87.22,
                    "y": 254.22,
                    "w": 9.8,
                    "t": 0.773
                  },
                  {
                    "x": 87.51,
                    "y": 253.15,
                    "w": 9.82,
                    "t": 0.774
                  },
                  {
                    "x": 87.79,
                    "y": 252.09,
                    "w": 9.85,
                    "t": 0.775
                  },
                  {
                    "x": 88.09,
                    "y": 251.03,
                    "w": 9.88,
                    "t": 0.776
                  },
                  {
                    "x": 88.38,
                    "y": 249.97,
                    "w": 9.92,
                    "t": 0.778
                  },
                  {
                    "x": 88.68,
                    "y": 248.91,
                    "w": 9.95,
                    "t": 0.779
                  },
                  {
                    "x": 88.98,
                    "y": 247.85,
                    "w": 9.98,
                    "t": 0.78
                  },
                  {
                    "x": 89.27,
                    "y": 246.8,
                    "w": 10.01,
                    "t": 0.782
                  },
                  {
                    "x": 89.57,
                    "y": 245.74,
                    "w": 10.02,
                    "t": 0.783
                  },
                  {
                    "x": 89.88,
                    "y": 244.68,
                    "w": 10.02,
                    "t": 0.784
                  },
                  {
                    "x": 90.18,
                    "y": 243.62,
                    "w": 9.99,
                    "t": 0.785
                  },
                  {
                    "x": 90.48,
                    "y": 242.56,
                    "w": 9.94,
                    "t": 0.787
                  },
                  {
                    "x": 90.79,
                    "y": 241.51,
                    "w": 9.86,
                    "t": 0.788
                  },
                  {
                    "x": 91.1,
                    "y": 240.45,
                    "w": 9.77,
                    "t": 0.789
                  },
                  {
                    "x": 91.4,
                    "y": 239.4,
                    "w": 9.65,
                    "t": 0.791
                  },
                  {
                    "x": 91.71,
                    "y": 238.34,
                    "w": 9.52,
                    "t": 0.792
                  },
                  {
                    "x": 92.02,
                    "y": 237.28,
                    "w": 9.37,
                    "t": 0.794
                  },
                  {
                    "x": 92.33,
                    "y": 236.23,
                    "w": 9.21,
                    "t": 0.795
                  },
                  {
                    "x": 92.65,
                    "y": 235.18,
                    "w": 9.03,
                    "t": 0.796
                  },
                  {
                    "x": 92.96,
                    "y": 234.12,
                    "w": 8.84,
                    "t": 0.798
                  },
                  {
                    "x": 93.27,
                    "y": 233.07,
                    "w": 8.64,
                    "t": 0.799
                  },
                  {
                    "x": 93.59,
                    "y": 232.01,
                    "w": 8.43,
                    "t": 0.801
                  },
                  {
                    "x": 93.91,
                    "y": 230.96,
                    "w": 8.21,
                    "t": 0.802
                  },
                  {
                    "x": 94.22,
                    "y": 229.91,
                    "w": 7.98,
                    "t": 0.803
                  },
                  {
                    "x": 94.54,
                    "y": 228.85,
                    "w": 7.75,
                    "t": 0.805
                  },
                  {
                    "x": 94.86,
                    "y": 227.8,
                    "w": 7.51,
                    "t": 0.806
                  },
                  {
                    "x": 95.17,
                    "y": 226.75,
                    "w": 7.26,
                    "t": 0.808
                  },
                  {
                    "x": 95.49,
                    "y": 225.69,
                    "w": 7.02,
                    "t": 0.809
                  },
                  {
                    "x": 95.81,
                    "y": 224.64,
                    "w": 6.76,
                    "t": 0.811
                  },
                  {
                    "x": 96.13,
                    "y": 223.59,
                    "w": 6.51,
                    "t": 0.812
                  },
                  {
                    "x": 96.45,
                    "y": 222.53,
                    "w": 6.25,
                    "t": 0.814
                  },
                  {
                    "x": 96.77,
                    "y": 221.48,
                    "w": 5.99,
                    "t": 0.815
                  },
                  {
                    "x": 97.09,
                    "y": 220.43,
                    "w": 5.73,
                    "t": 0.817
                  },
                  {
                    "x": 97.41,
                    "y": 219.38,
                    "w": 5.46,
                    "t": 0.819
                  },
                  {
                    "x": 97.73,
                    "y": 218.32,
                    "w": 5.2,
                    "t": 0.82
                  },
                  {
                    "x": 98.05,
                    "y": 217.27,
                    "w": 4.93,
                    "t": 0.822
                  },
                  {
                    "x": 98.36,
                    "y": 216.22,
                    "w": 4.66,
                    "t": 0.823
                  },
                  {
                    "x": 98.68,
                    "y": 215.17,
                    "w": 4.38,
                    "t": 0.825
                  },
                  {
                    "x": 99,
                    "y": 214.11,
                    "w": 4.11,
                    "t": 0.827
                  },
                  {
                    "x": 99.32,
                    "y": 213.06,
                    "w": 3.84,
                    "t": 0.829
                  },
                  {
                    "x": 99.63,
                    "y": 212,
                    "w": 3.57,
                    "t": 0.831
                  },
                  {
                    "x": 99.94,
                    "y": 210.95,
                    "w": 3.3,
                    "t": 0.832
                  },
                  {
                    "x": 100.26,
                    "y": 209.9,
                    "w": 3.03,
                    "t": 0.834
                  },
                  {
                    "x": 100.57,
                    "y": 208.84,
                    "w": 2.77,
                    "t": 0.836
                  },
                  {
                    "x": 100.88,
                    "y": 207.78,
                    "w": 2.52,
                    "t": 0.838
                  },
                  {
                    "x": 101.18,
                    "y": 206.73,
                    "w": 2.28,
                    "t": 0.84
                  },
                  {
                    "x": 101.49,
                    "y": 205.67,
                    "w": 2.04,
                    "t": 0.843
                  },
                  {
                    "x": 101.79,
                    "y": 204.61,
                    "w": 1.82,
                    "t": 0.845
                  },
                  {
                    "x": 102.08,
                    "y": 203.55,
                    "w": 1.61,
                    "t": 0.847
                  },
                  {
                    "x": 102.38,
                    "y": 202.49,
                    "w": 1.41,
                    "t": 0.85
                  },
                  {
                    "x": 102.66,
                    "y": 201.43,
                    "w": 1.24,
                    "t": 0.852
                  },
                  {
                    "x": 102.94,
                    "y": 200.37,
                    "w": 1.09,
                    "t": 0.855
                  },
                  {
                    "x": 103.22,
                    "y": 199.3,
                    "w": 0.96,
                    "t": 0.858
                  },
                  {
                    "x": 103.48,
                    "y": 198.23,
                    "w": 0.86,
                    "t": 0.861
                  },
                  {
                    "x": 103.74,
                    "y": 197.16,
                    "w": 0.79,
                    "t": 0.864
                  },
                  {
                    "x": 103.98,
                    "y": 196.09,
                    "w": 0.76,
                    "t": 0.868
                  },
                  {
                    "x": 104,
                    "y": 196,
                    "w": 0.76,
                    "t": 0.869
                  }
                ]
              ]
            },
            {
              "kind": "line",
              "id": "guide-line",
              "from": {
                "x": 374,
                "y": 318
              },
              "to": {
                "x": 464,
                "y": 318
              },
              "stroke_width": 2,
              "color": "#32ADE6FF",
              "opacity": 1,
              "cap": "round",
              "dashed": true
            },
            {
              "kind": "text",
              "id": "art-label",
              "position": {
                "x": 86,
                "y": 486
              },
              "text": "Physical nib: speed/pressure + lift-off taper",
              "font": "system",
              "font_family": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "font_size": 12,
              "line_height": 15,
              "text_style": "callout",
              "emphasized": true,
              "color": "#FFFFFFE6",
              "max_width": null
            }
          ],
          "hidden_anchors": []
        },
        "report": {
          "requested": 6,
          "visible": 6,
          "marks": [
            {
              "id": "png-box",
              "kind": "rect",
              "outcome": "visible"
            },
            {
              "id": "png-arc",
              "kind": "arc",
              "outcome": "visible"
            },
            {
              "id": "agent",
              "kind": "pointer",
              "outcome": "visible"
            },
            {
              "id": "nib-ring",
              "kind": "brush",
              "outcome": "visible"
            },
            {
              "id": "guide-line",
              "kind": "line",
              "outcome": "visible"
            },
            {
              "id": "art-label",
              "kind": "text",
              "outcome": "visible"
            }
          ],
          "summary": "6 of 6 marks visible.",
          "frame_id": "f3",
          "layout_metrics": {
            "horizontal_padding_min": 12,
            "horizontal_padding_max": 16,
            "vertical_padding_min": 6,
            "vertical_padding_max": 8,
            "obstacle_gap": 12,
            "default_stroke_width": 2
          }
        }
      }
    },
    {
      "tool": "guidekit_mark_show",
      "caption": "Frosted platter springs clear of bottom Composer obstacle + spotlight",
      "hold": 3400,
      "call": {
        "coordinate_space": "picture_px",
        "marks": [
          {
            "kind": "spotlight",
            "id": "focus",
            "anchor": {
              "target_id": "export_button"
            },
            "padding": 8,
            "radius": 12,
            "dim": 0.32
          },
          {
            "kind": "arc",
            "id": "export-arc",
            "anchor": {
              "target_id": "export_button"
            },
            "radius": 42,
            "start_degrees": -90,
            "end_degrees": 210,
            "width": 3.5,
            "color": "link"
          },
          {
            "kind": "platter",
            "id": "composer-safe",
            "position": {
              "x": 230,
              "y": 306
            },
            "width": 310,
            "height": 82,
            "heading": "PlatterPlacement active",
            "body": "Desired y=612 overlapped the Composer bar; shifted clear with 12 px gap.",
            "text_style": "callout",
            "radius": 14
          },
          {
            "kind": "pointer",
            "id": "agent",
            "position": {
              "x": 574,
              "y": 330
            },
            "treatment": "skydive",
            "speed_preset": "deliberate",
            "trail": true,
            "smear": true,
            "label": "Export PNG"
          }
        ]
      },
      "result": {
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_show",
        "is_error": false,
        "frame": {
          "protocol": "guidekit.agent-mark.v1",
          "operation": "show",
          "capture": "exclude",
          "version": 1,
          "status": "rendered",
          "guide_id": "skydive.export",
          "step_id": "step.1",
          "surface_id": "display.primary",
          "clip": {
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 720
          },
          "scale": 1,
          "input_passthrough": true,
          "generation": 4,
          "cancel_reason": null,
          "tokens": {
            "theme": "dark",
            "stroke": "#F3F4F6",
            "accent": "#60A5FA",
            "note_bg": "#111827",
            "note_fg": "#F3F4F6",
            "ghost_pointer": "#38BDF8",
            "heading_font": "\"Segoe Print\", \"Kaiti SC\", \"Hiragino Sans\", cursive, system-ui, sans-serif",
            "body_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif"
          },
          "items": [
            {
              "kind": "spotlight",
              "id": "focus",
              "hole": {
                "x": 1052,
                "y": 628,
                "width": 192,
                "height": 64
              },
              "radius": 12,
              "dim": 0.32
            },
            {
              "kind": "arc",
              "id": "export-arc",
              "center": {
                "x": 1148,
                "y": 660
              },
              "radius": 42,
              "start_degrees": -90,
              "end_degrees": 210,
              "stroke_width": 3.5,
              "color": "#60CDFFFF",
              "opacity": 1,
              "cap": "round"
            },
            {
              "kind": "platter",
              "id": "composer-safe",
              "bounds": {
                "x": 460,
                "y": 540,
                "width": 310,
                "height": 82
              },
              "desired_bounds": {
                "x": 460,
                "y": 612,
                "width": 310,
                "height": 82
              },
              "placement_offset": {
                "x": 0,
                "y": -72
              },
              "heading": "PlatterPlacement active",
              "heading_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "body": "Desired y=612 overlapped the Composer bar; shifted clear with 12 px gap.",
              "body_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "text_style": "callout",
              "font_size": 12,
              "line_height": 15,
              "emphasized": false,
              "tint": "#242424FF",
              "foreground": "#FFFFFFE6",
              "radius": 14,
              "padding_x": 16,
              "padding_y": 8,
              "dismissible": true,
              "motion": {
                "kind": "spring",
                "response": 0.34,
                "damping": 0.74
              },
              "settle_ms": 505
            },
            {
              "kind": "pointer",
              "id": "agent",
              "position": {
                "x": 1148,
                "y": 660
              },
              "state": "hover",
              "button": null,
              "angle": 0,
              "label": "Export PNG",
              "label_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "color": "#38BDF8",
              "motion": {
                "kind": "logarithmic",
                "preset": "deliberate"
              },
              "settle_ms": null,
              "treatment": "skydive",
              "speed_preset": "deliberate",
              "trail": true,
              "smear": true
            }
          ],
          "hidden_anchors": []
        },
        "report": {
          "requested": 4,
          "visible": 4,
          "marks": [
            {
              "id": "focus",
              "kind": "spotlight",
              "outcome": "visible"
            },
            {
              "id": "export-arc",
              "kind": "arc",
              "outcome": "visible"
            },
            {
              "id": "composer-safe",
              "kind": "platter",
              "outcome": "visible"
            },
            {
              "id": "agent",
              "kind": "pointer",
              "outcome": "visible"
            }
          ],
          "summary": "4 of 4 marks visible.",
          "frame_id": "f4",
          "layout_metrics": {
            "horizontal_padding_min": 12,
            "horizontal_padding_max": 16,
            "vertical_padding_min": 6,
            "vertical_padding_max": 8,
            "obstacle_gap": 12,
            "default_stroke_width": 2
          }
        }
      }
    },
    {
      "tool": "guidekit_mark_show",
      "caption": "Stale observation frame_id is refused; live overlay stays intact",
      "hold": 2600,
      "call": {
        "frame_id": "f4",
        "marks": [
          {
            "kind": "pointer",
            "id": "agent",
            "anchor": {
              "target_id": "export_menu"
            }
          }
        ]
      },
      "result": {
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_show",
        "is_error": true,
        "error": "stale observation: marks target frame f4 but the latest frame is f5; observe again and retry"
      }
    },
    {
      "tool": "guidekit_mark_patch",
      "caption": "Incremental patch removes spotlight, keeps arc & reports missing target",
      "hold": 3200,
      "call": {
        "remove": [
          "focus",
          "composer-safe"
        ],
        "upsert": [
          {
            "kind": "pointer",
            "id": "agent",
            "anchor": {
              "target_id": "export_button"
            },
            "state": "press",
            "button": "left",
            "motion": {
              "kind": "critical",
              "omega": 9
            },
            "label": "Done"
          },
          {
            "kind": "ripple",
            "id": "confirm-tap",
            "anchor": {
              "target_id": "export_button"
            },
            "duration_ms": 400,
            "color": "green"
          },
          {
            "kind": "platter",
            "id": "missing-platter",
            "anchor": {
              "target_id": "share_button"
            },
            "body": "Share link."
          }
        ]
      },
      "result": {
        "protocol": "guidekit.tool-call.v1",
        "tool": "guidekit_mark_patch",
        "is_error": false,
        "frame": {
          "protocol": "guidekit.agent-mark.v1",
          "operation": "show",
          "capture": "exclude",
          "version": 1,
          "status": "rendered",
          "guide_id": "skydive.export",
          "step_id": "step.1",
          "surface_id": "display.primary",
          "clip": {
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 720
          },
          "scale": 1,
          "input_passthrough": true,
          "generation": 6,
          "cancel_reason": null,
          "tokens": {
            "theme": "dark",
            "stroke": "#F3F4F6",
            "accent": "#60A5FA",
            "note_bg": "#111827",
            "note_fg": "#F3F4F6",
            "ghost_pointer": "#38BDF8",
            "heading_font": "\"Segoe Print\", \"Kaiti SC\", \"Hiragino Sans\", cursive, system-ui, sans-serif",
            "body_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif"
          },
          "items": [
            {
              "kind": "arc",
              "id": "export-arc",
              "center": {
                "x": 1148,
                "y": 660
              },
              "radius": 42,
              "start_degrees": -90,
              "end_degrees": 210,
              "stroke_width": 3.5,
              "color": "#60CDFFFF",
              "opacity": 1,
              "cap": "round"
            },
            {
              "kind": "pointer",
              "id": "agent",
              "position": {
                "x": 1148,
                "y": 660
              },
              "state": "press",
              "button": "left",
              "angle": 0,
              "label": "Done",
              "label_font": "system-ui, -apple-system, \"Segoe UI\", \"PingFang SC\", sans-serif",
              "color": "#38BDF8",
              "motion": {
                "kind": "critical",
                "omega": 9
              },
              "settle_ms": 1026
            },
            {
              "kind": "ripple",
              "id": "confirm-tap",
              "center": {
                "x": 1148,
                "y": 660
              },
              "radius": 24,
              "duration_ms": 400,
              "animated": true,
              "color": "#34C759FF",
              "stroke_width": 2
            }
          ],
          "hidden_anchors": [
            "share_button"
          ]
        },
        "report": {
          "requested": 4,
          "visible": 3,
          "marks": [
            {
              "id": "export-arc",
              "kind": "arc",
              "outcome": "visible"
            },
            {
              "id": "agent",
              "kind": "pointer",
              "outcome": "visible"
            },
            {
              "id": "confirm-tap",
              "kind": "ripple",
              "outcome": "visible"
            },
            {
              "id": "missing-platter",
              "kind": "platter",
              "outcome": "hidden",
              "missing_targets": [
                "share_button"
              ]
            }
          ],
          "summary": "3 of 4 marks visible. platter missing-platter hidden: missing target share_button.",
          "frame_id": "f6",
          "layout_metrics": {
            "horizontal_padding_min": 12,
            "horizontal_padding_max": 16,
            "vertical_padding_min": 6,
            "vertical_padding_max": 8,
            "obstacle_gap": 12,
            "default_stroke_width": 2
          }
        }
      }
    }
  ]
};
