// Author: Lars Op den Kamp (lars@opdenkamp-it.nl)
// Copyright (c) 2026 Op den Kamp IT Solutions


#ifndef MX_REMOTE_H
#define MX_REMOTE_H

/*
 * Generated from the mx-remote-ffi crate by cbindgen. Do not edit: every
 * change belongs in the Rust source, and this file is regenerated and diffed
 * in CI.
 */


#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * Bytes a [`mxr_uid_t`] needs when written as text, the terminator included.
 */
#define MXR_UID_STRING_LEN 36

/**
 * Receives infrared.
 */
#define MXR_FEATURE_IR_RX (1 << 0)

/**
 * Transmits infrared.
 */
#define MXR_FEATURE_IR_TX (1 << 1)

/**
 * Speaks CEC.
 */
#define MXR_FEATURE_CEC (1 << 2)

/**
 * Acts as a OneIP stream source.
 */
#define MXR_FEATURE_V2IP_SOURCE (1 << 3)

/**
 * Acts as a OneIP stream sink.
 */
#define MXR_FEATURE_V2IP_SINK (1 << 4)

/**
 * Routes video.
 */
#define MXR_FEATURE_VIDEO_ROUTING (1 << 5)

/**
 * Routes audio.
 */
#define MXR_FEATURE_AUDIO_ROUTING (1 << 6)

/**
 * Controls volume.
 */
#define MXR_FEATURE_VOLUME_CONTROL (1 << 7)

/**
 * Supports audio return.
 */
#define MXR_FEATURE_AUDIO_RETURN (1 << 8)

/**
 * Passes remote-control commands through.
 */
#define MXR_FEATURE_REMOTE_CONTROL (1 << 9)

/**
 * Installer setup has been completed.
 */
#define MXR_FEATURE_SETUP_COMPLETED (1 << 10)

/**
 * Is the master of its mesh.
 */
#define MXR_FEATURE_MESH_MASTER (1 << 11)

/**
 * Has a notification pending.
 */
#define MXR_FEATURE_STATUS_NOTIFY (1 << 12)

/**
 * Has a warning pending.
 */
#define MXR_FEATURE_STATUS_WARNING (1 << 13)

/**
 * Has an error pending.
 */
#define MXR_FEATURE_STATUS_ERROR (1 << 14)

/**
 * Is about to reboot.
 */
#define MXR_FEATURE_STATUS_REBOOT (1 << 15)

/**
 * Is a member of a mesh.
 */
#define MXR_FEATURE_MESH_MEMBER (1 << 16)

/**
 * Is an audio amplifier.
 */
#define MXR_FEATURE_AUDIO_AMPLIFIER (1 << 17)

/**
 * Is still booting.
 */
#define MXR_FEATURE_BOOTING (1 << 18)

/**
 * Is a management client rather than a device.
 */
#define MXR_FEATURE_MANAGER (1 << 19)

/**
 * Is in power-save mode.
 */
#define MXR_FEATURE_STATUS_POWER_SAVE (1 << 20)

/**
 * Supports meshing.
 */
#define MXR_FEATURE_MESH (1 << 21)

/**
 * Is a multiviewer.
 */
#define MXR_FEATURE_MULTIVIEWER (1 << 22)

/**
 * Has crashed since it last booted.
 */
#define MXR_FEATURE_STATUS_CRASHED (1 << 23)

/**
 * Supports video walls.
 */
#define MXR_FEATURE_VIDEO_WALL (1 << 24)

/**
 * Initialises the configuration it broadcasts.
 *
 * Firmware without this bit sends a device configuration built over
 * uninitialised memory, so fields it did not mean to write carry junk.
 */
#define MXR_FEATURE_CONFIG_INITIALISED (1 << 25)

/**
 * Receives one or more peers only by broadcast: the multicast path from that
 * peer is faulty, which is not necessarily this device. A peer whose multicast
 * reaches no one makes every device set it.
 */
#define MXR_FEATURE_STATUS_MCAST_FAULT (1 << 26)

/**
 * Powers its video processor down in power save. A device without it refuses
 * to enter power save.
 */
#define MXR_FEATURE_POWER_SAVE (1 << 27)

/**
 * Tags its uplink by the VLAN configuration it reports, and takes one written
 * to it.
 */
#define MXR_FEATURE_VLAN (1 << 28)

/**
 * Copies the overlay settings and logos of another unit when asked.
 */
#define MXR_FEATURE_OSD_SYNC (1 << 29)

/**
 * Is downloading or installing a firmware or video processor upgrade.
 * `MXR_FEATURE_STATUS_REBOOT` follows when it reboots to complete it.
 */
#define MXR_FEATURE_STATUS_UPGRADING (1 << 30)

/**
 * Flips on every reboot, so a peer that sees it change knows the device restarted.
 */
#define MXR_FEATURE_BOOT_BIT (1 << 31)

/**
 * HDMI output.
 */
#define MXR_BAY_HDMI_OUT (1 << 0)

/**
 * HDMI input.
 */
#define MXR_BAY_HDMI_IN (1 << 1)

/**
 * Digital audio output.
 */
#define MXR_BAY_AUDIO_DIG_OUT (1 << 2)

/**
 * Digital audio input.
 */
#define MXR_BAY_AUDIO_DIG_IN (1 << 3)

/**
 * Analogue audio output.
 */
#define MXR_BAY_AUDIO_ANA_OUT (1 << 4)

/**
 * Analogue audio input.
 */
#define MXR_BAY_AUDIO_ANA_IN (1 << 5)

/**
 * Infrared input.
 */
#define MXR_BAY_IR_IN (1 << 6)

/**
 * Infrared output.
 */
#define MXR_BAY_IR_OUT (1 << 7)

/**
 * Amplified audio output.
 */
#define MXR_BAY_AUDIO_AMP_OUT (1 << 8)

/**
 * Remote-control output.
 */
#define MXR_BAY_RC_OUT (1 << 9)

/**
 * Remote-control input.
 */
#define MXR_BAY_RC_IN (1 << 10)

/**
 * Dolby decoding.
 */
#define MXR_BAY_DOLBY (1 << 11)

/**
 * Switches itself off when idle.
 */
#define MXR_BAY_AUTO_OFF (1 << 12)

/**
 * Is a remote OneIP source.
 */
#define MXR_BAY_V2IP_SOURCE_REMOTE (1 << 13)

/**
 * Is a remote OneIP sink.
 */
#define MXR_BAY_V2IP_SINK_REMOTE (1 << 14)

/**
 * Is a local OneIP source.
 */
#define MXR_BAY_V2IP_SOURCE_LOCAL (1 << 15)

/**
 * Is a local OneIP sink.
 */
#define MXR_BAY_V2IP_SINK_LOCAL (1 << 16)

/**
 * The bay reports a fault.
 */
#define MXR_BAY_STATUS_FAULT (1 << 0)

/**
 * The bay is hidden from the user interface.
 */
#define MXR_BAY_STATUS_HIDDEN (1 << 1)

/**
 * The amplifier zone the bay drives is powered on.
 */
#define MXR_BAY_STATUS_POWERED (1 << 2)

/**
 * A signal is present.
 */
#define MXR_BAY_STATUS_SIGNAL_DETECTED (1 << 3)

/**
 * Hot-plug detect is asserted.
 */
#define MXR_BAY_STATUS_HPD_DETECTED (1 << 4)

/**
 * The signal is scrambled.
 */
#define MXR_BAY_STATUS_SIGNAL_SCRAMBLE (1 << 5)

/**
 * An HDBaseT link is up.
 */
#define MXR_BAY_STATUS_HDBT_CONNECTED (1 << 6)

/**
 * A CEC device answered.
 */
#define MXR_BAY_STATUS_CEC_DETECTED (1 << 7)

/**
 * The attached device was powered on.
 */
#define MXR_BAY_STATUS_POWERED_ON (1 << 8)

/**
 * The attached device was powered off.
 */
#define MXR_BAY_STATUS_POWERED_OFF (1 << 9)

/**
 * Audio return over HDMI is active.
 */
#define MXR_BAY_STATUS_AUDIO_ARC_HDMI (1 << 10)

/**
 * Audio return over optical is active.
 */
#define MXR_BAY_STATUS_AUDIO_ARC_OPTIC (1 << 11)

/**
 * Audio return over analogue is active.
 */
#define MXR_BAY_STATUS_AUDIO_ARC_ANALOG (1 << 12)

/**
 * The bay is offline.
 */
#define MXR_BAY_STATUS_OFFLINE (1 << 13)

/**
 * The OneIP decoder is disabled.
 */
#define MXR_BAY_STATUS_DECODER_DISABLE (1 << 14)

/**
 * The OneIP encoder is disabled.
 */
#define MXR_BAY_STATUS_ENCODER_DISABLE (1 << 15)

/**
 * CEC is switched off for this bay.
 */
#define MXR_BAY_STATUS_CEC_DISABLED (1 << 20)

/**
 * The OneIP encoder reports an error.
 */
#define MXR_BAY_STATUS_ENCODER_ERROR (1 << 21)

/**
 * The bay's name was generated - a default, or taken from CEC or the EDID -
 * rather than set by a user. A device that predates this bit never sets it,
 * so a clear bit does not prove a user set the name.
 */
#define MXR_BAY_STATUS_AUTO_NAME (1 << 24)

/**
 * The device lost its settings, so the bay's name and hidden flag are its
 * defaults: the library keeps the ones it already holds until the bit
 * clears. A device that predates this bit never sets it.
 */
#define MXR_BAY_STATUS_SETTINGS_LOST (1 << 25)

/**
 * Accepts audio.
 */
#define MXR_AUDIO_INPUT (1 << 0)

/**
 * Produces audio.
 */
#define MXR_AUDIO_OUTPUT (1 << 1)

/**
 * Sends a OneIP audio stream.
 */
#define MXR_AUDIO_V2IP_TX (1 << 2)

/**
 * Receives a OneIP audio stream.
 */
#define MXR_AUDIO_V2IP_RX (1 << 3)

/**
 * Carries HDMI audio.
 */
#define MXR_AUDIO_HDMI (1 << 4)

/**
 * Is an analogue RCA connector.
 */
#define MXR_AUDIO_RCA (1 << 5)

/**
 * Is an S/PDIF connector.
 */
#define MXR_AUDIO_SPDIF (1 << 6)

/**
 * Drives a trigger output.
 */
#define MXR_AUDIO_TRIGGER (1 << 7)

/**
 * Can be muted.
 */
#define MXR_AUDIO_MUTE (1 << 8)

/**
 * Can be routed to as an input.
 */
#define MXR_AUDIO_ROUTE_INPUT (1 << 9)

/**
 * Can be routed from as an output.
 */
#define MXR_AUDIO_ROUTE_OUTPUT (1 << 10)

/**
 * Accepts "no input" as a route.
 */
#define MXR_AUDIO_ROUTE_IN_NONE (1 << 11)

/**
 * Is an amplifier output.
 */
#define MXR_AUDIO_AMP_OUTPUT (1 << 12)

/**
 * Has a volume control.
 */
#define MXR_AUDIO_VOLUME_CONTROL (1 << 13)

/**
 * Has a gain control.
 */
#define MXR_AUDIO_GAIN_CONTROL (1 << 14)

/**
 * Keeps its audio source when the video route changes, while locked.
 */
#define MXR_AUDIO_AUDIO_LOCK (1 << 15)

/**
 * Digit 0.
 */
#define MXR_KEY_NUM0 0

/**
 * Digit 1.
 */
#define MXR_KEY_NUM1 1

/**
 * Digit 2.
 */
#define MXR_KEY_NUM2 2

/**
 * Digit 3.
 */
#define MXR_KEY_NUM3 3

/**
 * Digit 4.
 */
#define MXR_KEY_NUM4 4

/**
 * Digit 5.
 */
#define MXR_KEY_NUM5 5

/**
 * Digit 6.
 */
#define MXR_KEY_NUM6 6

/**
 * Digit 7.
 */
#define MXR_KEY_NUM7 7

/**
 * Digit 8.
 */
#define MXR_KEY_NUM8 8

/**
 * Digit 9.
 */
#define MXR_KEY_NUM9 9

/**
 * Confirm the highlighted item.
 */
#define MXR_KEY_SELECT 10

/**
 * Go back one step.
 */
#define MXR_KEY_BACK 11

/**
 * Navigate up.
 */
#define MXR_KEY_UP 12

/**
 * Navigate down.
 */
#define MXR_KEY_DOWN 13

/**
 * Navigate left.
 */
#define MXR_KEY_LEFT 14

/**
 * Navigate right.
 */
#define MXR_KEY_RIGHT 15

/**
 * Open the main menu.
 */
#define MXR_KEY_MENU 16

/**
 * Open the content menu.
 */
#define MXR_KEY_CONTENT_MENU 17

/**
 * Next channel.
 */
#define MXR_KEY_CHANNEL_UP 18

/**
 * Previous channel.
 */
#define MXR_KEY_CHANNEL_DOWN 19

/**
 * Start playback.
 */
#define MXR_KEY_PLAY 20

/**
 * Pause playback.
 */
#define MXR_KEY_PAUSE 21

/**
 * Stop playback.
 */
#define MXR_KEY_STOP 22

/**
 * Start recording.
 */
#define MXR_KEY_RECORD 23

/**
 * Fast forward.
 */
#define MXR_KEY_FAST_FORWARD 24

/**
 * Rewind.
 */
#define MXR_KEY_REWIND 25

/**
 * Red colour key.
 */
#define MXR_KEY_RED 26

/**
 * Green colour key.
 */
#define MXR_KEY_GREEN 27

/**
 * Yellow colour key.
 */
#define MXR_KEY_YELLOW 28

/**
 * Blue colour key.
 */
#define MXR_KEY_BLUE 29

/**
 * Open help.
 */
#define MXR_KEY_HELP 30

/**
 * Show information.
 */
#define MXR_KEY_INFORMATION 31

/**
 * Open teletext.
 */
#define MXR_KEY_TEXT 32

/**
 * Open the programme guide.
 */
#define MXR_KEY_GUIDE 33

/**
 * Open video on demand.
 */
#define MXR_KEY_VIDEO_ON_DEMAND 34

/**
 * Return to the previous channel.
 */
#define MXR_KEY_PREVIOUS_CHANNEL 80

/**
 * Toggle 3D mode.
 */
#define MXR_KEY_MODE_3D 81

/**
 * Toggle subtitles.
 */
#define MXR_KEY_SUBTITLE 82

/**
 * Select an audio track.
 */
#define MXR_KEY_SOUND_SELECT 83

/**
 * Select an input.
 */
#define MXR_KEY_INPUT_SELECT 84

/**
 * Eject the medium.
 */
#define MXR_KEY_EJECT 85

/**
 * Next chapter.
 */
#define MXR_KEY_NEXT_CHAPTER 86

/**
 * Previous chapter.
 */
#define MXR_KEY_PREV_CHAPTER 87

/**
 * Open interactive services.
 */
#define MXR_KEY_INTERACTIVE 128

/**
 * Open search.
 */
#define MXR_KEY_SEARCH 129

/**
 * Sky home key.
 */
#define MXR_KEY_SKY 130

/**
 * Base of the range carrying a raw CEC user-control code.
 */
#define MXR_KEY_CUSTOM_CEC 1280

/**
 * Base of the range carrying a raw Sky key code.
 */
#define MXR_KEY_CUSTOM_SKY 2048

/**
 * The target joins the mesh of the controller `param` names.
 */
#define MXR_MESH_OP_REGISTER 0

/**
 * The target leaves the mesh of the controller `param` names.
 */
#define MXR_MESH_OP_UNREGISTER 1

/**
 * The unit `param` names takes the target's place in the mesh.
 */
#define MXR_MESH_OP_REPLACE 2

/**
 * The target picks new stream addresses.
 */
#define MXR_MESH_OP_REGENERATE_ADDRESSES 3

/**
 * The target announces itself as a mesh controller; `param` carries its
 * priority and installer id.
 */
#define MXR_MESH_OP_REPORT_CONTROLLER 4

/**
 * The target takes over as mesh controller from the unit `param` names.
 */
#define MXR_MESH_OP_PROMOTE_CONTROLLER 5

/**
 * The target hands its source addresses back to automatic assignment.
 */
#define MXR_MESH_OP_AUTO_ADDRESSES 6

/**
 * The target takes over as PTP grandmaster from the sender.
 */
#define MXR_MESH_OP_PTP_TAKE_OVER 7

/**
 * The sender reports the target as its mesh controller.
 */
#define MXR_MESH_OP_REPORT_MEMBERSHIP 255

/**
 * With `MXR_MESH_OP_PROMOTE_CONTROLLER`: the promotion corrects a member
 * that reports another controller, rather than taking over a mesh.
 */
#define MXR_MESH_OP_FLAG_PROMOTE_CORRECTIVE (1 << 0)

/**
 * The multiviewer reports no window layout.
 */
#define MXR_MV_VIEW_MODE_UNKNOWN 0

/**
 * One full-screen window.
 */
#define MXR_MV_VIEW_MODE_SINGLE 1

/**
 * Picture in picture.
 */
#define MXR_MV_VIEW_MODE_PIP 2

/**
 * Two windows, large.
 */
#define MXR_MV_VIEW_MODE_TWO_SCREEN_LARGE 3

/**
 * Two windows, small.
 */
#define MXR_MV_VIEW_MODE_TWO_SCREEN_SMALL 4

/**
 * Three windows, large.
 */
#define MXR_MV_VIEW_MODE_THREE_SCREEN_LARGE 5

/**
 * Three windows, small.
 */
#define MXR_MV_VIEW_MODE_THREE_SCREEN_SMALL 6

/**
 * Four windows, equal size.
 */
#define MXR_MV_VIEW_MODE_FOUR_SCREEN_EQUAL 7

/**
 * Four windows, small.
 */
#define MXR_MV_VIEW_MODE_FOUR_SCREEN_SMALL 8

/**
 * The multiviewer reports no picture-in-picture position.
 */
#define MXR_MV_PIP_POSITION_UNKNOWN 0

/**
 * Top left.
 */
#define MXR_MV_PIP_POSITION_LEFT_TOP 1

/**
 * Bottom left.
 */
#define MXR_MV_PIP_POSITION_LEFT_BOTTOM 2

/**
 * Top right.
 */
#define MXR_MV_PIP_POSITION_RIGHT_TOP 3

/**
 * Bottom right.
 */
#define MXR_MV_PIP_POSITION_RIGHT_BOTTOM 4

/**
 * The multiviewer reports no picture-in-picture size.
 */
#define MXR_MV_PIP_SIZE_UNKNOWN 0

/**
 * Small.
 */
#define MXR_MV_PIP_SIZE_SMALL 1

/**
 * Medium.
 */
#define MXR_MV_PIP_SIZE_MEDIUM 2

/**
 * Large.
 */
#define MXR_MV_PIP_SIZE_LARGE 3

/**
 * The multiviewer reports no output mode.
 */
#define MXR_MV_OUTPUT_UNKNOWN 0

/**
 * 4096x2160p60.
 */
#define MXR_MV_OUTPUT_DCI4K_P60 1

/**
 * 4096x2160p50.
 */
#define MXR_MV_OUTPUT_DCI4K_P50 2

/**
 * 3840x2160p60.
 */
#define MXR_MV_OUTPUT_UHD_P60 3

/**
 * 3840x2160p50.
 */
#define MXR_MV_OUTPUT_UHD_P50 4

/**
 * 3840x2160p30.
 */
#define MXR_MV_OUTPUT_UHD_P30 5

/**
 * 3840x2160p25.
 */
#define MXR_MV_OUTPUT_UHD_P25 6

/**
 * 1920x1200p60, reduced blanking.
 */
#define MXR_MV_OUTPUT_WUXGA_P60_RB 7

/**
 * 1920x1080p60.
 */
#define MXR_MV_OUTPUT_HD1080_P60 8

/**
 * 1920x1080p50.
 */
#define MXR_MV_OUTPUT_HD1080_P50 9

/**
 * 1360x768p60.
 */
#define MXR_MV_OUTPUT_WXGA_P60 10

/**
 * 1280x800p60.
 */
#define MXR_MV_OUTPUT_WXGA800_P60 11

/**
 * 1280x720p60.
 */
#define MXR_MV_OUTPUT_HD720_P60 12

/**
 * 1280x720p50.
 */
#define MXR_MV_OUTPUT_HD720_P50 13

/**
 * 1024x768p60.
 */
#define MXR_MV_OUTPUT_XGA_P60 14

/**
 * The multiviewer reports no HDCP mode.
 */
#define MXR_MV_HDCP_UNKNOWN 0

/**
 * HDCP 1.4.
 */
#define MXR_MV_HDCP_V14 1

/**
 * HDCP 2.2.
 */
#define MXR_MV_HDCP_V22 2

/**
 * Content protection off.
 */
#define MXR_MV_HDCP_OFF 3

/**
 * The multiviewer reports no EDID template.
 */
#define MXR_MV_EDID_UNKNOWN 0

/**
 * 4K2K60 4:4:4, stereo 2.0.
 */
#define MXR_MV_EDID_4K2K60_444_STEREO 1

/**
 * 4K2K60 4:4:4, Dolby/DTS 5.1.
 */
#define MXR_MV_EDID_4K2K60_444_DOLBY_DTS_51 2

/**
 * 4K2K60 4:4:4, HD audio 7.1.
 */
#define MXR_MV_EDID_4K2K60_444_HD_AUDIO_71 3

/**
 * 4K2K30 4:4:4, stereo 2.0.
 */
#define MXR_MV_EDID_4K2K30_444_STEREO 4

/**
 * 4K2K30 4:4:4, Dolby/DTS 5.1.
 */
#define MXR_MV_EDID_4K2K30_444_DOLBY_DTS_51 5

/**
 * 4K2K30 4:4:4, HD audio 7.1.
 */
#define MXR_MV_EDID_4K2K30_444_HD_AUDIO_71 6

/**
 * 1080p, stereo 2.0.
 */
#define MXR_MV_EDID_1080P_STEREO 7

/**
 * 1080p, Dolby/DTS 5.1.
 */
#define MXR_MV_EDID_1080P_DOLBY_DTS_51 8

/**
 * 1080p, HD audio 7.1.
 */
#define MXR_MV_EDID_1080P_HD_AUDIO_71 9

/**
 * 1920x1200, stereo 2.0.
 */
#define MXR_MV_EDID_1920X1200_STEREO 10

/**
 * 1680x1050, stereo 2.0.
 */
#define MXR_MV_EDID_1680X1050_STEREO 11

/**
 * 1600x1200, stereo 2.0.
 */
#define MXR_MV_EDID_1600X1200_STEREO 12

/**
 * 1440x900, stereo 2.0.
 */
#define MXR_MV_EDID_1440X900_STEREO 13

/**
 * 1360x768, stereo 2.0.
 */
#define MXR_MV_EDID_1360X768_STEREO 14

/**
 * 1280x1024, stereo 2.0.
 */
#define MXR_MV_EDID_1280X1024_STEREO 15

/**
 * 1024x768, stereo 2.0.
 */
#define MXR_MV_EDID_1024X768_STEREO 16

/**
 * 720p, stereo 2.0.
 */
#define MXR_MV_EDID_720P_STEREO 17

/**
 * Whatever the display connected to the HDMI output presents. The template a
 * multiviewer leaves the factory with.
 */
#define MXR_MV_EDID_COPY_OUTPUT 18

/**
 * The EDID loaded onto the device.
 */
#define MXR_MV_EDID_CUSTOM 19

/**
 * The multiviewer reports no IT-content mode.
 */
#define MXR_MV_ITC_UNKNOWN 0

/**
 * Video content.
 */
#define MXR_MV_ITC_VIDEO 1

/**
 * PC content.
 */
#define MXR_MV_ITC_PC 2

/**
 * The multiviewer reports no aspect ratio.
 */
#define MXR_MV_ASPECT_UNKNOWN 0

/**
 * Fill the window.
 */
#define MXR_MV_ASPECT_FULL 1

/**
 * 16:9.
 */
#define MXR_MV_ASPECT_RATIO_16_9 2

/**
 * Off.
 */
#define MXR_MV_BOOL_OFF 0

/**
 * On.
 */
#define MXR_MV_BOOL_ON 1

/**
 * The multiviewer reports no value.
 */
#define MXR_MV_BOOL_UNKNOWN 255

/**
 * The multiviewer reports no source.
 */
#define MXR_MV_SOURCE_UNKNOWN 0

/**
 * Input 1.
 */
#define MXR_MV_SOURCE_INPUT_1 1

/**
 * Input 2.
 */
#define MXR_MV_SOURCE_INPUT_2 2

/**
 * Input 3.
 */
#define MXR_MV_SOURCE_INPUT_3 3

/**
 * Input 4.
 */
#define MXR_MV_SOURCE_INPUT_4 4

/**
 * Disables the decoder while the display is off.
 */
#define MXR_V2IP_SETTING_SINK_CHECK_POWER (1 << 0)

/**
 * Disables the HDMI output while there is no signal.
 */
#define MXR_V2IP_SETTING_SINK_OFF_NO_SIGNAL (1 << 1)

/**
 * Sends infrared modulated.
 */
#define MXR_V2IP_SETTING_IR_TX_MODULATED (1 << 2)

/**
 * Lights the status LED.
 */
#define MXR_V2IP_SETTING_STATUS_LED (1 << 3)

/**
 * Lights the network port LEDs.
 */
#define MXR_V2IP_SETTING_NETWORK_LED (1 << 4)

/**
 * Runs the fan in quiet mode.
 */
#define MXR_V2IP_SETTING_FAN_QUIET (1 << 5)

/**
 * Accepts CEC combo keys.
 */
#define MXR_V2IP_SETTING_CEC_COMBO_KEYS (1 << 6)

/**
 * Accepts CEC combo keys for the device's own input.
 */
#define MXR_V2IP_SETTING_CEC_COMBO_INPUT (1 << 7)

/**
 * The global infrared port's profile, carried in `ir_profile`.
 */
#define MXR_V2IP_SETTING_IR_PROFILE (1 << 8)

/**
 * The output infrared port's profile, carried in `ir_profile_sink`.
 */
#define MXR_V2IP_SETTING_IR_PROFILE_SINK (1 << 9)

/**
 * The stored infrared profiles, carried in `ir_profiles`. Never written.
 */
#define MXR_V2IP_SETTING_IR_PROFILES (1 << 10)

/**
 * The idle minutes before the device powers down, carried in
 * `mxr_v2ip_power_save_t.auto_minutes`.
 */
#define MXR_V2IP_SETTING_AUTO_POWER_SAVE (1 << 11)

/**
 * The daily power save windows, carried in `mxr_v2ip_power_save_t`'s `start`
 * and `end`.
 */
#define MXR_V2IP_SETTING_POWER_SAVE_SCHEDULE (1 << 12)

/**
 * The device's clock has been set, on/off. Never written.
 */
#define MXR_V2IP_SETTING_CLOCK_SET (1 << 13)

/**
 * The PTP mode, carried in `mxr_v2ip_ptp_settings_t`'s `mode`.
 */
#define MXR_V2IP_SETTING_PTP_MODE (1 << 14)

/**
 * The PTP domain, carried in `mxr_v2ip_ptp_settings_t`'s `domain`.
 */
#define MXR_V2IP_SETTING_PTP_DOMAIN (1 << 15)

/**
 * The PTP grandmaster priority1, carried in `mxr_v2ip_ptp_settings_t`'s
 * `priority1`.
 */
#define MXR_V2IP_SETTING_PTP_PRIORITY1 (1 << 16)

/**
 * The source's audio goes out as an AES67 flow, where the source allows. An
 * on/off setting.
 */
#define MXR_V2IP_SETTING_AES67 (1 << 17)

/**
 * The level the device powers down to in power save, which it picks itself,
 * read with `mxr_v2ip_power_save_level()`. Writing it switches power save on.
 */
#define MXR_V2IP_SETTING_POWER_SAVE_LEVEL (1 << 18)

/**
 * The interval between PTP announce messages, carried in
 * `mxr_v2ip_ptp_messages_t`'s `log_announce_interval`.
 */
#define MXR_V2IP_SETTING_PTP_ANNOUNCE (1 << 19)

/**
 * The interval between PTP sync messages, in `log_sync_interval`.
 */
#define MXR_V2IP_SETTING_PTP_SYNC (1 << 20)

/**
 * The interval between PTP delay requests, in `log_delay_req_interval`.
 */
#define MXR_V2IP_SETTING_PTP_DELAY_REQ (1 << 21)

/**
 * The announce intervals before a silent PTP master is dropped, in
 * `announce_timeout`.
 */
#define MXR_V2IP_SETTING_PTP_ANNOUNCE_TIMEOUT (1 << 22)

/**
 * The DSCP of the PTP messages, in `dscp`.
 */
#define MXR_V2IP_SETTING_PTP_DSCP (1 << 23)

/**
 * The minutes after which a heard SAP announcement is forgotten, in
 * `mxr_v2ip_ptp_messages_t`'s `sap_expire_min`.
 */
#define MXR_V2IP_SETTING_SAP_EXPIRE (1 << 24)

/**
 * Listens for SAP announcements. An on/off setting.
 */
#define MXR_V2IP_SETTING_SAP_LISTEN (1 << 25)

/**
 * Sends SAP announcements. An on/off setting.
 */
#define MXR_V2IP_SETTING_SAP_ANNOUNCE (1 << 26)

/**
 * The seconds between SAP announcements, in `sap_interval_s`.
 */
#define MXR_V2IP_SETTING_SAP_INTERVAL (1 << 27)

/**
 * Never powers down by itself; a power save request still powers it down.
 * An on/off setting, which a power save level write switches off.
 */
#define MXR_V2IP_SETTING_POWER_SAVE_DISABLED (1 << 28)

/**
 * The TTL of the device's streams, in `mxr_v2ip_ptp_messages_t`'s
 * `stream_ttl`. Reported only by a device with an encoder.
 */
#define MXR_V2IP_SETTING_STREAM_TTL (1 << 29)

/**
 * Connects to the cloud service. An on/off setting; a device that does not
 * report it connects regardless.
 */
#define MXR_V2IP_SETTING_CLOUD (1 << 30)

/**
 * The angle the device's HDMI output is turned by, in
 * `mxr_v2ip_ptp_messages_t`'s `sink_rotation`. Reported only by a device
 * with an HDMI output.
 */
#define MXR_V2IP_SETTING_SINK_ROTATION (1 << 31)

/**
 * The TTL a OneIP device's streams carry until it is set.
 */
#define MXR_V2IP_STREAM_TTL_DEFAULT 64

/**
 * The largest angle a OneIP device's HDMI output is turned by, in degrees.
 */
#define MXR_V2IP_SINK_ROTATION_MAX 359

/**
 * `mode`: never.
 */
#define MXR_V2IP_DOWNMIX_OFF 0

/**
 * `mode`: when the display's EDID lists two PCM channels or fewer.
 */
#define MXR_V2IP_DOWNMIX_AUTO 1

/**
 * `mode`: always.
 */
#define MXR_V2IP_DOWNMIX_ALWAYS 2

/**
 * `level`: scaled so the mix never clips.
 */
#define MXR_V2IP_DOWNMIX_LEVEL_NORMALISED 0

/**
 * `level`: unscaled, with dialogue at the level it has in stereo.
 */
#define MXR_V2IP_DOWNMIX_LEVEL_UNSCALED 1

/**
 * The largest percent a OneIP output mixes its LFE channel in at.
 */
#define MXR_V2IP_DOWNMIX_LFE_MAX 100

/**
 * Bytes in a OneIP device's locale name, its NUL included.
 */
#define MXR_V2IP_LOCALE_LEN 9

/**
 * The UDP port a OneIP unit sends its live preview to, on the group
 * `mxr_v2ip_preview()` names.
 */
#define MXR_V2IP_PREVIEW_PORT 50024

/**
 * The output plays a stream from a description.
 */
#define MXR_V2IP_SDP_FLAG_ACTIVE (1 << 0)

/**
 * And nothing else, as no video is routed to it.
 */
#define MXR_V2IP_SDP_FLAG_AUDIO_ONLY (1 << 1)

/**
 * `clock_mode` and `clock_state` hold the video processor's answer.
 */
#define MXR_V2IP_SDP_FLAG_CLOCK (1 << 2)

/**
 * No encoding.
 */
#define MXR_V2IP_SDP_ENCODING_NONE 0

/**
 * 16-bit linear PCM.
 */
#define MXR_V2IP_SDP_ENCODING_L16 1

/**
 * 24-bit linear PCM.
 */
#define MXR_V2IP_SDP_ENCODING_L24 2

/**
 * AM824.
 */
#define MXR_V2IP_SDP_ENCODING_AM824 3

/**
 * No media clock given.
 */
#define MXR_V2IP_SDP_MEDIA_CLOCK_NONE 0

/**
 * Direct, at an offset from the reference clock.
 */
#define MXR_V2IP_SDP_MEDIA_CLOCK_DIRECT 1

/**
 * The sender's.
 */
#define MXR_V2IP_SDP_MEDIA_CLOCK_SENDER 2

/**
 * No reference clock given.
 */
#define MXR_V2IP_SDP_REF_CLOCK_NONE 0

/**
 * PTP.
 */
#define MXR_V2IP_SDP_REF_CLOCK_PTP 1

/**
 * A traceable clock.
 */
#define MXR_V2IP_SDP_REF_CLOCK_TRACEABLE 2

/**
 * The sender's local MAC.
 */
#define MXR_V2IP_SDP_REF_CLOCK_LOCAL_MAC 3

/**
 * Timed by arrival.
 */
#define MXR_V2IP_SDP_CLOCK_MODE_ARRIVAL 0

/**
 * Timed by PTP.
 */
#define MXR_V2IP_SDP_CLOCK_MODE_PTP 1

/**
 * Timed by the sender.
 */
#define MXR_V2IP_SDP_CLOCK_MODE_SENDER 2

/**
 * Idle.
 */
#define MXR_V2IP_SDP_CLOCK_STATE_IDLE 0

/**
 * Running its servo.
 */
#define MXR_V2IP_SDP_CLOCK_STATE_SERVO 1

/**
 * Aligning.
 */
#define MXR_V2IP_SDP_CLOCK_STATE_ALIGNING 2

/**
 * Timed.
 */
#define MXR_V2IP_SDP_CLOCK_STATE_TIMED 3

/**
 * Parked.
 */
#define MXR_V2IP_SDP_CLOCK_STATE_PARKED 4

/**
 * Playing untimed.
 */
#define MXR_V2IP_SDP_CLOCK_STATE_UNTIMED 5

/**
 * The timing is not supported.
 */
#define MXR_V2IP_SDP_CLOCK_STATE_UNSUPPORTED 6

/**
 * No level.
 */
#define MXR_V2IP_POWER_SAVE_LEVEL_NONE 0

/**
 * Part of the video processing powers down.
 */
#define MXR_V2IP_POWER_SAVE_LEVEL_REDUCED 1

/**
 * All of the video processing powers down.
 */
#define MXR_V2IP_POWER_SAVE_LEVEL_LOW 2

/**
 * Everything but the network powers down.
 */
#define MXR_V2IP_POWER_SAVE_LEVEL_OFF 3

/**
 * The unit can power down to this level.
 */
#define MXR_UNIT_POWER_SAVE_SUPPORTED (1 << 0)

/**
 * A signal on the HDMI input wakes the unit.
 */
#define MXR_UNIT_POWER_SAVE_INPUT_WAKE (1 << 1)

/**
 * The display powering on wakes the unit, and the unit can power it on.
 */
#define MXR_UNIT_POWER_SAVE_OUTPUT_WAKE (1 << 2)

/**
 * No PTP.
 */
#define MXR_V2IP_PTP_MODE_OFF 0

/**
 * Follows a grandmaster, and never becomes one.
 */
#define MXR_V2IP_PTP_MODE_FOLLOWER 1

/**
 * Follows a grandmaster, or becomes one when there is none.
 */
#define MXR_V2IP_PTP_MODE_AUTO 2

/**
 * A changed setting takes effect after a reboot.
 */
#define MXR_UNIT_REBOOT_REQUIRED (1 << 0)

/**
 * A newer video processor image is available.
 */
#define MXR_UNIT_FPGA_UPGRADE (1 << 1)

/**
 * The IP configuration comes from DHCP.
 */
#define MXR_UNIT_DHCP (1 << 2)

/**
 * The IP configuration was changed through the mesh, and is reverted unless
 * the mesh controller confirms it within `net_revert_s`.
 */
#define MXR_UNIT_NET_PENDING (1 << 3)

/**
 * The fan runs in quiet mode.
 */
#define MXR_UNIT_FAN_QUIET (1 << 4)

/**
 * Powered by an external supply rather than PoE.
 */
#define MXR_UNIT_EXTERNAL_PSU (1 << 5)

/**
 * The video processor runs with its IP configured. Without it
 * `encoder_health` and `decoder_health` carry nothing.
 */
#define MXR_UNIT_FPGA_CONFIGURED (1 << 6)

/**
 * The encoder is enabled.
 */
#define MXR_UNIT_ENCODER_ACTIVE (1 << 7)

/**
 * The decoder is enabled.
 */
#define MXR_UNIT_DECODER_ACTIVE (1 << 8)

/**
 * The decoder disables itself without a display.
 */
#define MXR_UNIT_AUTO_DISABLE (1 << 9)

/**
 * The decoder disabled itself without a display.
 */
#define MXR_UNIT_AUTO_DISABLE_ACTIVE (1 << 10)

/**
 * The HDMI output switches off without a signal.
 */
#define MXR_UNIT_OFF_NO_SIGNAL (1 << 11)

/**
 * The HDMI output switched off without a signal.
 */
#define MXR_UNIT_OFF_NO_SIGNAL_ACTIVE (1 << 12)

/**
 * Display power is checked before the decoder is enabled.
 */
#define MXR_UNIT_POWER_CHECK (1 << 13)

/**
 * `boot_count` is reported.
 */
#define MXR_UNIT_BOOT_COUNT (1 << 14)

/**
 * `fan_rpm` is reported.
 */
#define MXR_UNIT_FAN_SPEED (1 << 15)

/**
 * The unit can be located with `mxr_locate_unit()`.
 */
#define MXR_UNIT_LOCATE_SUPPORTED (1 << 16)

/**
 * The unit is being located: its board-ID LED flashes, and an output shows
 * "Locate Device".
 */
#define MXR_UNIT_LOCATE (1 << 17)

/**
 * The update service offered the unit a firmware upgrade, which waits to be
 * installed or is downloading or installing.
 */
#define MXR_UNIT_FIRMWARE_UPGRADE (1 << 18)

/**
 * The unit is writing an upgrade to its firmware or video processor flash,
 * until it restarts. Its picture is gone meanwhile.
 */
#define MXR_UNIT_UPGRADE_INSTALLING (1 << 19)

/**
 * The device runs PTP and the block holds its state.
 */
#define MXR_V2IP_PTP_VALID (1 << 0)

/**
 * The device locked to a master since its PTP started, so its mesh holds a
 * time.
 */
#define MXR_V2IP_PTP_FOLLOWED (1 << 1)

/**
 * Not locked.
 */
#define MXR_V2IP_PTP_LOCK_UNLOCKED 0

/**
 * Locking.
 */
#define MXR_V2IP_PTP_LOCK_LOCKING 1

/**
 * Locked.
 */
#define MXR_V2IP_PTP_LOCK_LOCKED 2

/**
 * The block carries a configuration. A block without it carries nothing.
 */
#define MXR_V2IP_VLAN_VALID (1 << 0)

/**
 * Untagged frames arriving on the uplink are dropped instead of reaching the
 * device.
 */
#define MXR_V2IP_VLAN_TRUNK (1 << 1)

/**
 * Reported by the device: the configuration is applied, and reverted unless
 * the mesh controller confirms it. Never written.
 */
#define MXR_V2IP_VLAN_PENDING (1 << 2)

/**
 * Sent by the mesh controller: a pending configuration it heard, which the
 * device then keeps.
 */
#define MXR_V2IP_VLAN_CONFIRM (1 << 3)

/**
 * Reported by the device: it has an SFP port. Never written.
 */
#define MXR_V2IP_VLAN_HAS_SFP (1 << 4)

/**
 * No pattern.
 */
#define MXR_V2IP_TEST_PATTERN_OFF 0

/**
 * Colour bars.
 */
#define MXR_V2IP_TEST_PATTERN_BARS 1

/**
 * One flat colour, the test card's `colour`.
 */
#define MXR_V2IP_TEST_PATTERN_FLAT 2

/**
 * A ramp.
 */
#define MXR_V2IP_TEST_PATTERN_RAMP 3

/**
 * A grid.
 */
#define MXR_V2IP_TEST_PATTERN_GRID 4

/**
 * A strip.
 */
#define MXR_V2IP_TEST_PATTERN_STRIP 5

/**
 * A test card.
 */
#define MXR_V2IP_TEST_PATTERN_CARD 6

/**
 * No tone.
 */
#define MXR_V2IP_TONE_MODE_OFF 0

/**
 * A continuous tone.
 */
#define MXR_V2IP_TONE_MODE_CONTINUOUS 1

/**
 * A channel ident.
 */
#define MXR_V2IP_TONE_MODE_IDENT 2

/**
 * A line-up tone, which needs two channels or more.
 */
#define MXR_V2IP_TONE_MODE_LINEUP 3

/**
 * A beep on each lip-sync mark.
 */
#define MXR_V2IP_TONE_MODE_BEEP 4

/**
 * The sink can draw the test card.
 */
#define MXR_V2IP_TESTCARD_SUPPORTED (1 << 0)

/**
 * The output shows the pattern.
 */
#define MXR_V2IP_TESTCARD_SHOWING (1 << 1)

/**
 * The tone plays on the output.
 */
#define MXR_V2IP_TESTCARD_PLAYING (1 << 2)

/**
 * A pattern change has yet to reach the video processor.
 */
#define MXR_V2IP_TESTCARD_PATTERN_PENDING (1 << 3)

/**
 * A tone change has yet to reach the video processor.
 */
#define MXR_V2IP_TESTCARD_TONE_PENDING (1 << 4)

/**
 * A lip-sync change has yet to reach the video processor.
 */
#define MXR_V2IP_TESTCARD_SYNC_PENDING (1 << 5)

/**
 * A tone on the left channel.
 */
#define MXR_AMP_TEST_TONE_LEFT_TONE 0

/**
 * A tone on the right channel.
 */
#define MXR_AMP_TEST_TONE_RIGHT_TONE 1

/**
 * Noise on the left channel.
 */
#define MXR_AMP_TEST_TONE_LEFT_NOISE 2

/**
 * Noise on the right channel.
 */
#define MXR_AMP_TEST_TONE_RIGHT_NOISE 3

/**
 * A tone on both channels.
 */
#define MXR_AMP_TEST_TONE_BOTH_TONE 4

/**
 * Noise on both channels.
 */
#define MXR_AMP_TEST_TONE_BOTH_NOISE 5

/**
 * The sync copies captions.
 */
#define MXR_OSD_SYNC_WHAT_CAPTIONS (1 << 0)

/**
 * Which logo is shown, and where.
 */
#define MXR_OSD_SYNC_WHAT_LOGO (1 << 1)

/**
 * Background colours.
 */
#define MXR_OSD_SYNC_WHAT_BACKGROUNDS (1 << 2)

/**
 * The logo images in the four slots.
 */
#define MXR_OSD_SYNC_WHAT_LOGO_SLOTS (1 << 3)

/**
 * The unit is taking the sync.
 */
#define MXR_OSD_SYNC_STATE_TAKING 0

/**
 * Every setting written and committed.
 */
#define MXR_OSD_SYNC_STATE_DONE 1

/**
 * Failed, for the reason the report gives.
 */
#define MXR_OSD_SYNC_STATE_FAILED 2

/**
 * Kept for later, as the unit's video processor is off in power save.
 */
#define MXR_OSD_SYNC_STATE_DEFERRED 3

/**
 * A preview sync's settings are all written and shown, not stored.
 */
#define MXR_OSD_SYNC_STATE_PREVIEWING 4

/**
 * A preview sync's settings were put back, for the reason the report gives.
 */
#define MXR_OSD_SYNC_STATE_REVERTED 5

/**
 * A message is set. Without it the other fields are empty.
 */
#define MXR_OSD_MESSAGE_SET (1 << 0)

/**
 * The output shows it, rather than another message ahead of it.
 */
#define MXR_OSD_MESSAGE_SHOWN (1 << 1)

/**
 * The unit's video processor composes the message layer.
 */
#define MXR_OSD_MESSAGE_SUPPORTED (1 << 2)

/**
 * The unit did not take the write it answers, and reports the message it
 * kept.
 */
#define MXR_OSD_MESSAGE_REFUSED (1 << 3)

/**
 * After the unit's own upgrade, Locate Device and encrypted source messages.
 */
#define MXR_OSD_MESSAGE_PRIORITY_LOW 0

/**
 * Between them.
 */
#define MXR_OSD_MESSAGE_PRIORITY_NORMAL 1

/**
 * Before them.
 */
#define MXR_OSD_MESSAGE_PRIORITY_TOP 2

/**
 * The longest message text a unit takes, in bytes.
 */
#define MXR_OSD_MESSAGE_TEXT_MAX 255

/**
 * The setting sets a caption.
 */
#define MXR_OSD_SYNC_TYPE_CAPTION 0

/**
 * The setting sets which logo is shown, and where.
 */
#define MXR_OSD_SYNC_TYPE_LOGO 1

/**
 * The setting sets a background colour.
 */
#define MXR_OSD_SYNC_TYPE_BACKGROUND 2

/**
 * Large outputs, which every value but `SMALL` also means.
 */
#define MXR_OSD_SYNC_SIZE_LARGE 1

/**
 * Small outputs.
 */
#define MXR_OSD_SYNC_SIZE_SMALL 2

/**
 * A caption's lines aligned to the left.
 */
#define MXR_OSD_CAPTION_ALIGN_LEFT 0

/**
 * Centred.
 */
#define MXR_OSD_CAPTION_ALIGN_CENTRE 1

/**
 * To the right.
 */
#define MXR_OSD_CAPTION_ALIGN_RIGHT 2

/**
 * The layout's default.
 */
#define MXR_OSD_CAPTION_ALIGN_DEFAULT 255

/**
 * A caption's text read as plain text.
 */
#define MXR_OSD_CAPTION_FORMAT_PLAIN 0

/**
 * As Markdown.
 */
#define MXR_OSD_CAPTION_FORMAT_MARKDOWN 1

/**
 * The layout's default.
 */
#define MXR_OSD_CAPTION_FORMAT_DEFAULT 255

/**
 * The caption fields a setting gives. A field left out keeps what the unit
 * has.
 */
#define MXR_OSD_CAPTION_FIELD_FONT (1 << 0)

/**
 * The size.
 */
#define MXR_OSD_CAPTION_FIELD_SIZE (1 << 1)

/**
 * The horizontal position.
 */
#define MXR_OSD_CAPTION_FIELD_X (1 << 2)

/**
 * The vertical position.
 */
#define MXR_OSD_CAPTION_FIELD_Y (1 << 3)

/**
 * The alignment.
 */
#define MXR_OSD_CAPTION_FIELD_ALIGN (1 << 4)

/**
 * The format.
 */
#define MXR_OSD_CAPTION_FIELD_FORMAT (1 << 5)

/**
 * The colour.
 */
#define MXR_OSD_CAPTION_FIELD_COLOUR (1 << 6)

/**
 * The wrap width.
 */
#define MXR_OSD_CAPTION_FIELD_WRAP (1 << 7)

/**
 * The text.
 */
#define MXR_OSD_CAPTION_FIELD_TEXT (1 << 8)

/**
 * The layout's default text, in place of `MXR_OSD_CAPTION_FIELD_TEXT` and
 * with no text given: the unit goes back to its default caption, drawn in its
 * own locale, before the other fields apply. A unit whose firmware predates it
 * keeps the text it has.
 */
#define MXR_OSD_CAPTION_FIELD_DEFAULT_TEXT (1 << 15)

/**
 * The logo fields a setting gives. A field left out keeps what the unit
 * has.
 */
#define MXR_OSD_LOGO_FIELD_LOGO (1 << 0)

/**
 * The horizontal position.
 */
#define MXR_OSD_LOGO_FIELD_X (1 << 1)

/**
 * The vertical position.
 */
#define MXR_OSD_LOGO_FIELD_Y (1 << 2)

/**
 * The unit was replaced with the one that asked.
 */
#define MXR_MESH_REPLACE_REPLACED 0

/**
 * The unit that asked is a member of a mesh, or is on a default serial.
 */
#define MXR_MESH_REPLACE_REFUSED 1

/**
 * The unit named is not one the controller lists as replaceable.
 */
#define MXR_MESH_REPLACE_NOT_FOUND 2

/**
 * The unit that asked lacks a OneIP source, OneIP sink or multiviewer
 * feature of the unit named.
 */
#define MXR_MESH_REPLACE_NOT_CAPABLE 3

/**
 * The controller could not replace the unit.
 */
#define MXR_MESH_REPLACE_FAILED 4

/**
 * A membership change of the controller's own has not completed, such as
 * handing the controller role over.
 */
#define MXR_MESH_REPLACE_BUSY 5

/**
 * Neither primary nor failsafe: in no mesh, or not settled yet.
 */
#define MXR_CONTROLLER_ROLE_NONE 0

/**
 * The mesh's primary controller.
 */
#define MXR_CONTROLLER_ROLE_PRIMARY 1

/**
 * The failsafe, holding a copy of the primary's state.
 */
#define MXR_CONTROLLER_ROLE_FAILSAFE 2

/**
 * The colour space a OneIP sink scales its output to.
 */
#define MXR_V2IP_COLOUR_RGB 0

/**
 * YCbCr 4:4:4. See `MXR_V2IP_COLOUR_RGB`.
 */
#define MXR_V2IP_COLOUR_YCBCR444 1

/**
 * YCbCr 4:2:2. See `MXR_V2IP_COLOUR_RGB`.
 */
#define MXR_V2IP_COLOUR_YCBCR422 2

/**
 * YCbCr 4:2:0. See `MXR_V2IP_COLOUR_RGB`.
 */
#define MXR_V2IP_COLOUR_YCBCR420 3

/**
 * Lowest refresh rate a OneIP output stage accepts, in Hz.
 */
#define MXR_V2IP_SCALING_REFRESH_MIN 24

/**
 * Highest refresh rate a OneIP output stage accepts, in Hz.
 */
#define MXR_V2IP_SCALING_REFRESH_MAX 120

/**
 * A window's horizontal origin must be a multiple of this.
 */
#define MXR_VIDEO_WALL_POS_ALIGN 64

/**
 * A window's width must be a multiple of this.
 */
#define MXR_VIDEO_WALL_WIDTH_ALIGN 4

/**
 * Neither side of a window may be smaller than this.
 */
#define MXR_VIDEO_WALL_MIN_SIZE 64

/**
 * Bytes a device, bay or port name needs, the terminator included.
 *
 * The wire field is 16 bytes wide. The rest is headroom for the names this
 * library derives rather than reads, which that width does not bound.
 */
#define MXR_NAME_LEN 32

/**
 * Bytes a serial number needs, the terminator included.
 */
#define MXR_SERIAL_LEN 32

/**
 * Bytes a model name needs, the terminator included.
 */
#define MXR_MODEL_LEN 48

/**
 * Bytes a firmware version string needs, the terminator included.
 *
 * The wire field is 128 bytes and is not NUL-terminated when full.
 */
#define MXR_VERSION_LEN 129

/**
 * Bytes a hello string field needs as it was announced, the terminator
 * included: the wire field is 16 bytes and is not NUL-terminated when full.
 */
#define MXR_HELLO_FIELD_LEN 17

/**
 * Bytes a signal description such as `1080p60 444 8` needs, the terminator
 * included.
 */
#define MXR_SIGNAL_TYPE_LEN 48

/**
 * Bytes a device's system-status message needs, the terminator included.
 */
#define MXR_MESSAGE_LEN 128

/**
 * Number of EQ bands an amplifier zone carries.
 *
 * Written as a literal because the generated header needs one, and checked
 * against the core crate's value below so the two cannot drift apart.
 */
#define MXR_AMP_EQ_BANDS 5

/**
 * Bytes in `mxr_bay_content_field_t.key`, its NUL included.
 */
#define MXR_BAY_CONTENT_KEY_LEN 32

/**
 * Bytes in `mxr_bay_content_field_t.value`, its NUL included.
 */
#define MXR_BAY_CONTENT_VALUE_LEN 256

/**
 * Bytes in one EDID: a base block and exactly one extension block.
 */
#define MXR_EDID_LEN 256

/**
 * The most units a controller lists as replaceable.
 */
#define MXR_MESH_REPLACE_UNITS_MAX 32

/**
 * Bytes in a bay name of `mxr_mesh_replace_unit_t`, its NUL included.
 */
#define MXR_MESH_REPLACE_NAME_LEN 17

/**
 * Bytes in a name or value of `mxr_mesh_setting_t`, its NUL included.
 */
#define MXR_MESH_SETTING_LEN 256

/**
 * The most bytes a unit's kept settings take as they are carried: each
 * setting a byte of name length, the name, a byte of value length and the
 * value.
 */
#define MXR_MESH_CONFIG_MAX 1984

/**
 * The most bays a controller's numbering holds: up to 256 of each mode.
 */
#define MXR_MESH_BAYS_MAX 512

/**
 * The most parts a controller hello lists: the state, and the four overlay
 * logo slots.
 */
#define MXR_CONTROLLER_PARTS_MAX 5

/**
 * The most fields a port's metadata holds.
 */
#define MXR_PORT_METADATA_FIELDS_MAX 16

/**
 * The most bytes a port's metadata takes as it is carried: each field its
 * key, a NUL, its value and a NUL.
 */
#define MXR_PORT_METADATA_MAX 1024

/**
 * Bytes in a key of `mxr_port_metadata_field_t`, its NUL included.
 */
#define MXR_PORT_METADATA_KEY_LEN 32

/**
 * Bytes in a value of `mxr_port_metadata_field_t`, its NUL included.
 */
#define MXR_PORT_METADATA_VALUE_LEN 256

/**
 * Bytes an IPv4 address needs when written as text, the terminator included.
 */
#define MXR_IP_STRING_LEN 16

/**
 * How many inputs a multiviewer has.
 *
 * Written as a literal because the generated header needs one, and checked
 * against the core crate's value below so the two cannot drift apart.
 */
#define MXR_MULTIVIEWER_INPUTS 4

/**
 * How many pairs a UTP cable diagnostic covers.
 */
#define MXR_UTP_PAIRS 4

/**
 * Set when the frame carries a scaling mode and refresh rate.
 */
#define MXR_SCALING_FLAG_MODE_VALID (1 << 0)

/**
 * Set when the frame carries the scaling options.
 */
#define MXR_SCALING_FLAG_OPTIONS_VALID (1 << 1)

/**
 * Set when the frame carries the second group of scaling options.
 *
 * Firmware with those options sets this on every configuration it sends about
 * itself, so it doubles as the report that the device has them at all. It is
 * read only from a sender that says it initialises its configuration: on one
 * that does not, this bit is uninitialised stack and the settings behind it
 * would be invented rather than misread.
 */
#define MXR_SCALING_FLAG_OPTIONS2_VALID (1 << 4)

/**
 * Set when the output follows its source's format instead of a fixed one.
 */
#define MXR_SCALING_FLAG_MATCH_SOURCE (1 << 5)

/**
 * Set when the output declines 4:2:0 rather than scaling it.
 */
#define MXR_SCALING_FLAG_SKIP_420 (1 << 6)

/**
 * Set when the output scales automatically.
 */
#define MXR_SCALING_FLAG_AUTO_SCALING (1 << 7)

/**
 * The output infrared port follows the global one.
 */
#define MXR_V2IP_IR_PROFILE_NOT_SET -1

/**
 * One past the highest infrared profile.
 */
#define MXR_V2IP_IR_PROFILE_MAX 18

/**
 * Minutes in a day: every power save time is below this.
 */
#define MXR_V2IP_MINUTES_PER_DAY 1440

/**
 * The highest PTP domain a OneIP device runs in.
 */
#define MXR_V2IP_PTP_DOMAIN_MAX 127

/**
 * Bytes in `mxr_time_zone_t.zone`, its NUL included.
 */
#define MXR_TIME_ZONE_NAME_LEN 48

/**
 * Bytes in `mxr_time_zone_t.rule`, its NUL included.
 */
#define MXR_TIME_ZONE_RULE_LEN 64

/**
 * The ports in `mxr_v2ip_vlan_t::port`.
 */
#define MXR_V2IP_VLAN_PORTS 3

/**
 * The index of the SFP port in `mxr_v2ip_vlan_t::port`.
 */
#define MXR_V2IP_VLAN_PORT_SFP 0

/**
 * The highest VLAN id: 0 means untagged, and 4095 is reserved by IEEE 802.1Q.
 */
#define MXR_V2IP_VLAN_ID_MAX 4094

/**
 * The most temperatures a unit reports.
 */
#define MXR_UNIT_MAX_TEMPERATURES 6

/**
 * Bytes in `mxr_unit_status_t.status_message`, its NUL included.
 */
#define MXR_UNIT_STATUS_MESSAGE_LEN 49

/**
 * The longest session description a OneIP output takes, in bytes.
 */
#define MXR_V2IP_SDP_MAX 2048

/**
 * Bytes in `mxr_v2ip_sink_sdp_t.name`, its NUL included.
 */
#define MXR_V2IP_SDP_NAME_LEN 48

/**
 * Bytes in `mxr_v2ip_sink_sdp_t.layout`, its NUL included.
 */
#define MXR_V2IP_SDP_LAYOUT_LEN 8

/**
 * The most sources `mxr_set_v2ip_source_filter()` can name for one output.
 */
#define MXR_V2IP_SOURCE_FILTER_MAX 89

/**
 * The highest driver state `mxr_set_rc_settings()` takes.
 */
#define MXR_RC_STATUS_MAX 15

/**
 * The longest status text `mxr_set_rc_settings()` takes, in bytes.
 */
#define MXR_RC_STATUS_NAME_MAX 15

/**
 * The logo slots an overlay sync can copy.
 */
#define MXR_OSD_SYNC_SLOTS 4

/**
 * Bytes in `mxr_osd_sync_report_t.reason`, its NUL included.
 */
#define MXR_OSD_SYNC_REASON_LEN 65

/**
 * The longest a unit holds an overlay preview before it reverts it on its
 * own, in seconds (`mxr_send_osd_preview()`). A timeout of 0 stands for 300.
 */
#define MXR_OSD_PREVIEW_TIMEOUT_MAX 3600

/**
 * How many syncs `mxr_request_osd_settings()` reads the settings of, the
 * ones asked about last.
 */
#define MXR_OSD_SETTINGS_ASKED 8

/**
 * Bytes in `mxr_osd_message_t.text`, its NUL included.
 */
#define MXR_OSD_MESSAGE_TEXT_LEN 256

/**
 * The power save levels a unit reports what it offers at.
 */
#define MXR_UNIT_POWER_SAVE_LEVELS 4

/**
 * The lowest test tone frequency, in Hz.
 */
#define MXR_V2IP_TONE_FREQ_MIN 20

/**
 * The highest test tone frequency, in Hz.
 */
#define MXR_V2IP_TONE_FREQ_MAX 20000

/**
 * The quietest test tone level, in dBFS.
 */
#define MXR_V2IP_TONE_LEVEL_MIN -60

/**
 * The most channels a test tone plays on.
 */
#define MXR_V2IP_TONE_CHANNELS_MAX 8

/**
 * The largest lip-sync beep offset, in sample periods.
 */
#define MXR_V2IP_SYNC_OFFSET_MAX 16777215

/**
 * The shortest lip-sync beep, in milliseconds.
 */
#define MXR_V2IP_SYNC_BEEP_MS_MIN 1

/**
 * The longest lip-sync beep, in milliseconds.
 */
#define MXR_V2IP_SYNC_BEEP_MS_MAX 10000

/**
 * The audio return channel a bay is carrying.
 */
enum mxr_arc_status_t
#ifdef __cplusplus
  : int32_t
#endif // __cplusplus
 {
  /**
   * No audio is being returned.
   */
  MXR_ARC_INACTIVE = 0,
  /**
   * Returned over HDMI.
   */
  MXR_ARC_HDMI = 1,
  /**
   * Returned over optical.
   */
  MXR_ARC_OPTICAL = 2,
  /**
   * Returned over analogue.
   */
  MXR_ARC_ANALOG = 3,
};
#ifndef __cplusplus
typedef int32_t mxr_arc_status_t;
#endif // __cplusplus

/**
 * The high-level state of a device on the network.
 */
enum mxr_device_status_t
#ifdef __cplusplus
  : int32_t
#endif // __cplusplus
 {
  /**
   * Reachable and reporting.
   */
  MXR_DEVICE_ONLINE = 0,
  /**
   * Has stopped answering.
   */
  MXR_DEVICE_OFFLINE = 1,
  /**
   * Announced a reboot.
   */
  MXR_DEVICE_REBOOTING = 2,
  /**
   * Still coming up.
   */
  MXR_DEVICE_BOOTING = 3,
  /**
   * Present but not participating.
   */
  MXR_DEVICE_INACTIVE = 4,
};
#ifndef __cplusplus
typedef int32_t mxr_device_status_t;
#endif // __cplusplus

/**
 * The CEC power state of whatever is connected to a bay.
 */
enum mxr_power_status_t
#ifdef __cplusplus
  : int32_t
#endif // __cplusplus
 {
  /**
   * The bay has not reported a power state.
   */
  MXR_POWER_UNKNOWN = 0,
  /**
   * Powered on.
   */
  MXR_POWER_ON = 1,
  /**
   * Powered off.
   */
  MXR_POWER_OFF = 2,
};
#ifndef __cplusplus
typedef int32_t mxr_power_status_t;
#endif // __cplusplus

/**
 * How a call ended.
 *
 * Everything but [`mxr_result_t::MXR_OK`] is negative, so `if (rc < 0)` is a
 * complete test and a new code cannot turn a failure into a success.
 */
enum mxr_result_t
#ifdef __cplusplus
  : int32_t
#endif // __cplusplus
 {
  /**
   * The call did what was asked.
   */
  MXR_OK = 0,
  /**
   * A pointer was null, a buffer too small, or a string not UTF-8.
   */
  MXR_ERR_INVALID_ARGUMENT = -1,
  /**
   * No device, bay or source by that name has been heard from.
   *
   * A device reports itself when it feels like it, so this is as likely to
   * mean "not yet" as "never": the same call may succeed later.
   */
  MXR_ERR_NOT_FOUND = -2,
  /**
   * The addressed device speaks a protocol older than the command needs.
   *
   * It would discard the frame without answering, so nothing was sent.
   */
  MXR_ERR_PROTOCOL_TOO_OLD = -3,
  /**
   * The client has no socket, because it was never started or was closed.
   */
  MXR_ERR_NOT_CONNECTED = -4,
  /**
   * The socket write failed, or the socket could not be opened.
   */
  MXR_ERR_IO = -5,
  /**
   * The addressee does not do what was asked of it.
   */
  MXR_ERR_UNSUPPORTED = -6,
  /**
   * The device has not reported something the request is assembled from.
   */
  MXR_ERR_NOT_REPORTED = -7,
  /**
   * A panic was caught at the boundary. The library's state is unknown.
   */
  MXR_ERR_PANIC = -8,
};
#ifndef __cplusplus
typedef int32_t mxr_result_t;
#endif // __cplusplus

/**
 * Which of a OneIP device's streams an address describes.
 */
enum mxr_stream_kind_t
#ifdef __cplusplus
  : int32_t
#endif // __cplusplus
 {
  /**
   * The video stream.
   */
  MXR_STREAM_VIDEO = 0,
  /**
   * The audio stream.
   */
  MXR_STREAM_AUDIO = 1,
  /**
   * The ancillary-data stream.
   */
  MXR_STREAM_ANC = 2,
  /**
   * The audio-return stream.
   */
  MXR_STREAM_ARC = 3,
};
#ifndef __cplusplus
typedef int32_t mxr_stream_kind_t;
#endif // __cplusplus

/**
 * A flag a device may not have reported.
 *
 * Firmware sends only what it has, so "off" and "never said" are different
 * answers and a two-valued flag would have to pick one of them for both.
 */
enum mxr_tribool_t
#ifdef __cplusplus
  : int8_t
#endif // __cplusplus
 {
  /**
   * The device has not reported this.
   */
  MXR_UNKNOWN = -1,
  /**
   * Reported, and false.
   */
  MXR_FALSE = 0,
  /**
   * Reported, and true.
   */
  MXR_TRUE = 1,
};
#ifndef __cplusplus
typedef int8_t mxr_tribool_t;
#endif // __cplusplus

/**
 * What a statistics report says about a sink's decoder.
 */
enum mxr_v2ip_decoder_detail_t
#ifdef __cplusplus
  : int32_t
#endif // __cplusplus
 {
  /**
   * The report carried no decoder block: the sender's firmware predates it.
   */
  MXR_V2IP_DECODER_ABSENT = 0,
  /**
   * The block is there and the decoder has never answered.
   */
  MXR_V2IP_DECODER_NEVER_ANSWERED = 1,
  /**
   * The block carries a reading.
   */
  MXR_V2IP_DECODER_ANSWERED = 2,
};
#ifndef __cplusplus
typedef int32_t mxr_v2ip_decoder_detail_t;
#endif // __cplusplus

/**
 * A running client. Opaque: everything about it is reached through the
 * functions below.
 */
typedef struct mxr_remote_t mxr_remote_t;

/**
 * The 16-byte identifier of a device on the network.
 *
 * All zero is the empty identifier, which is how the protocol says "no
 * device" - see `mxr_uid_is_zero()`.
 */
typedef struct {
  /**
   * The raw identifier, in wire order.
   */
  uint8_t bytes[16];
} mxr_uid_t;

/**
 * The signal format a device reports, packed into one 16-bit word.
 *
 * Read it with the `mxr_signal_type_*` functions rather than by shifting it
 * directly: the bit depth in it is an index into a table rather than a depth,
 * and two different encodings both mean "nothing configured".
 */
typedef uint16_t mxr_signal_type_t;

/**
 * A single bay: the device it is on, and its port number there.
 */
typedef struct {
  /**
   * The device the bay belongs to.
   */
  mxr_uid_t device;
  /**
   * The bay's port number on that device.
   */
  uint16_t port;
} mxr_bay_uid_t;

/**
 * A stream's sample rate and channel count.
 */
typedef struct {
  /**
   * Sample rate in Hz.
   */
  uint32_t sample_rate;
  /**
   * Channel count.
   */
  uint8_t channels;
} mxr_audio_format_t;

/**
 * One stream of a route the caller assembles.
 */
typedef struct {
  /**
   * The multicast group, as a dotted quad. Null or empty sends the slot
   * zeroed, naming no group for that stream.
   *
   * It is not a way to leave one stream alone. The firmware decides
   * whether a sink has a manual route at all by reading the video and
   * ancillary slots, so an empty one of those disqualifies the whole
   * route rather than preserving anything - see
   * `mxr_select_source_addr()`.
   */
  const char *ip;
  /**
   * The destination UDP port. Zero means the standard port for the stream
   * this slot names.
   */
  uint16_t port;
} mxr_stream_addr_t;

/**
 * One entry of a mesh's source list: a source unit and its three streams.
 *
 * The ports go out as given; zero is not replaced by a standard port here.
 */
typedef struct {
  /**
   * The source unit.
   */
  mxr_uid_t uid;
  /**
   * Its video stream. A null or empty address sends the slot zeroed.
   */
  mxr_stream_addr_t video;
  /**
   * Its audio stream. A null or empty address sends the slot zeroed.
   */
  mxr_stream_addr_t audio;
  /**
   * Its ancillary-data stream. A null or empty address sends the slot
   * zeroed.
   */
  mxr_stream_addr_t anc;
} mxr_v2ip_source_entry_t;

/**
 * The window a sink is currently told to show.
 *
 * This is the pollable view of a sink's window, not the persisted video wall
 * setting: on a sink running the wall module a write here is transient,
 * because that module pushes its own target window back within about a
 * second.
 */
typedef struct {
  /**
   * The sink this window belongs to.
   */
  mxr_uid_t target;
  /**
   * Window origin, horizontal.
   */
  uint16_t pos_x;
  /**
   * Window origin, vertical.
   */
  uint16_t pos_y;
  /**
   * Window width.
   */
  uint16_t width;
  /**
   * Window height.
   */
  uint16_t height;
} mxr_tiling_config_t;

/**
 * The remote-control configuration of a source bay.
 */
typedef struct {
  /**
   * The device this configuration belongs to.
   */
  mxr_uid_t target;
  /**
   * The control method, as the wire value.
   *
   * Zero is infrared, a method a bay really uses, so it is not a stand-in
   * for "not reported". Check that `mxr_rc_settings()` returned `MXR_OK`
   * before reading this: a device that has not sent its settings yet
   * leaves the struct as the caller allocated it, and a zeroed one then
   * reads as a bay set to infrared. `mxr_bay_info_t` answers the same
   * question with a `has_rc_type` flag beside its `rc_type`.
   */
  uint8_t rc_target;
  /**
   * The control target's address, empty when unset.
   */
  char ip[MXR_IP_STRING_LEN];
  /**
   * Whether CEC is enabled.
   */
  bool cec_enabled;
  /**
   * Whether CEC powers the sink on automatically.
   */
  bool cec_auto_on;
  /**
   * Whether remote-control commands are forwarded.
   */
  bool forward_rc;
  /**
   * Whether infrared is forwarded.
   */
  bool forward_ir;
  /**
   * The driver state on the source, as the wire value. One above the last
   * this library knows is passed through as it arrived.
   */
  uint8_t rc_status;
  /**
   * The driver-reported status string, empty when unknown.
   */
  char status_name[MXR_NAME_LEN];
} mxr_rc_settings_t;

/**
 * The three streams a manual route points a OneIP sink at.
 */
typedef struct {
  /**
   * The video stream, at port 50020 unless the port says otherwise.
   */
  mxr_stream_addr_t video;
  /**
   * The audio stream, at port 50022 unless the port says otherwise.
   */
  mxr_stream_addr_t audio;
  /**
   * The ancillary-data stream, at port 50021 unless the port says
   * otherwise.
   */
  mxr_stream_addr_t anc;
} mxr_v2ip_route_t;

/**
 * A ProAmp8 zone's gain, delay, tone and power settings.
 *
 * Gains and volume limits run 0-248 in 0.5dB steps, with 200 as 0dB. Tone and
 * EQ values are neutral at 128.
 */
typedef struct {
  /**
   * Left channel gain.
   */
  uint8_t gain_left;
  /**
   * Right channel gain.
   */
  uint8_t gain_right;
  /**
   * Lowest volume the zone may be set to.
   */
  uint8_t volume_min;
  /**
   * Highest volume the zone may be set to.
   */
  uint8_t volume_max;
  /**
   * Bass tone control.
   */
  uint8_t bass;
  /**
   * Treble tone control.
   */
  uint8_t treble;
  /**
   * 0 = normal, 1 = bridged.
   */
  uint8_t bridged;
  /**
   * Power-on mode.
   */
  uint8_t power_mode;
  /**
   * Signal level that switches the zone on automatically.
   */
  uint8_t power_level;
  /**
   * Left channel delay, in milliseconds.
   */
  uint32_t delay_left;
  /**
   * Right channel delay, in milliseconds.
   */
  uint32_t delay_right;
  /**
   * Idle time before the zone powers down, in seconds.
   */
  uint32_t power_timeout;
  /**
   * Left channel EQ, from 100Hz to 10KHz.
   */
  uint8_t eq_left[MXR_AMP_EQ_BANDS];
  /**
   * Right channel EQ, from 100Hz to 10KHz.
   */
  uint8_t eq_right[MXR_AMP_EQ_BANDS];
} mxr_amp_zone_settings_t;

/**
 * A mesh operation: what it asks, the device it concerns, and its parameter.
 *
 * `kind` is one of the `MXR_MESH_OP_` values. `param` is a uid for every
 * operation but two, where it carries 32-bit little-endian words:
 * `MXR_MESH_OP_REPORT_CONTROLLER` the priority and the installer id, and
 * `MXR_MESH_OP_REPORT_MEMBERSHIP` the flags (bit 0: lost settings) and the
 * sender's membership token.
 *
 * `token` and `flags` go with `MXR_MESH_OP_REGISTER` and
 * `MXR_MESH_OP_PROMOTE_CONTROLLER`: the membership token the unit holds from
 * then on, and `MXR_MESH_OP_FLAG_` values. With either nonzero the frame is
 * 48 bytes, which units from protocol 0x35 read; with both zero it is the 40
 * every unit takes.
 */
typedef struct {
  /**
   * What the operation asks.
   */
  uint8_t kind;
  /**
   * The device it concerns.
   */
  mxr_uid_t target;
  /**
   * Its parameter.
   */
  mxr_uid_t param;
  /**
   * The membership token it gives, zero for none.
   */
  uint32_t token;
  /**
   * Its `MXR_MESH_OP_FLAG_` flags.
   */
  uint32_t flags;
} mxr_mesh_operation_t;

/**
 * A OneIP device's power save settings, beside `mxr_v2ip_device_settings_t`
 * rather than in it so that struct keeps its size.
 *
 * Which of them the device has reported is in that struct's `valid`.
 */
typedef struct {
  /**
   * The idle minutes before the device powers down by itself, 0 for never,
   * when `valid` has `MXR_V2IP_SETTING_AUTO_POWER_SAVE`.
   */
  uint16_t auto_minutes;
  /**
   * When each day's power save window starts, Monday first, in minutes
   * after midnight in the device's time zone, when `valid` has
   * `MXR_V2IP_SETTING_POWER_SAVE_SCHEDULE`.
   */
  uint16_t start[7];
  /**
   * When each day's window ends. A window ending before it starts runs
   * past midnight, and one ending where it starts means none that day.
   */
  uint16_t end[7];
} mxr_v2ip_power_save_t;

/**
 * A OneIP device's settings.
 *
 * A setting is reported only when its `MXR_V2IP_SETTING_*` bit is set in
 * `valid`, and a device reports every setting it has.
 */
typedef struct {
  /**
   * `MXR_V2IP_SETTING_*` bits of the settings reported so far.
   */
  uint32_t valid;
  /**
   * `MXR_V2IP_SETTING_*` values of the on/off settings among `valid`.
   */
  uint32_t flags;
  /**
   * The infrared profiles stored on the device, bit n for profile n, when
   * `valid` has `MXR_V2IP_SETTING_IR_PROFILES`.
   */
  uint32_t ir_profiles;
  /**
   * The global infrared port's profile, when `valid` has
   * `MXR_V2IP_SETTING_IR_PROFILE`.
   */
  int8_t ir_profile;
  /**
   * The output infrared port's profile, when `valid` has
   * `MXR_V2IP_SETTING_IR_PROFILE_SINK`. `MXR_V2IP_IR_PROFILE_NOT_SET` means
   * it follows the global one.
   */
  int8_t ir_profile_sink;
} mxr_v2ip_device_settings_t;

/**
 * How a OneIP device paces its PTP messages, its SAP timings, its streams'
 * TTL and its output's rotation, which a frame carries in the same block.
 * Intervals are base-2 logarithms of seconds, so -3 is 125 ms and 1 is 2 s.
 * Each value is meaningful only behind its `MXR_V2IP_SETTING_PTP_*`,
 * `MXR_V2IP_SETTING_SAP_*`, `MXR_V2IP_SETTING_STREAM_TTL` or
 * `MXR_V2IP_SETTING_SINK_ROTATION` bit in
 * `mxr_v2ip_device_settings_t`'s `valid`.
 */
typedef struct {
  /**
   * Between announce messages.
   */
  int8_t log_announce_interval;
  /**
   * Between sync messages.
   */
  int8_t log_sync_interval;
  /**
   * Between delay requests.
   */
  int8_t log_delay_req_interval;
  /**
   * The announce intervals before a silent master is dropped.
   */
  uint8_t announce_timeout;
  /**
   * The DSCP of the messages, at most 63.
   */
  uint8_t dscp;
  /**
   * The minutes after which a heard SAP announcement is forgotten.
   */
  uint8_t sap_expire_min;
  /**
   * The seconds between the device's SAP announcements.
   */
  uint16_t sap_interval_s;
  /**
   * The TTL of the device's streams, 1 to 255. A device whose video
   * processor cannot change it keeps the setting and sends
   * `MXR_V2IP_STREAM_TTL_DEFAULT`.
   */
  uint8_t stream_ttl;
  /**
   * The degrees the device's HDMI output is turned by, clockwise, at most
   * `MXR_V2IP_SINK_ROTATION_MAX`.
   */
  uint16_t sink_rotation;
  /**
   * The step the output turns by: the device takes only an angle that is
   * a multiple of it, and 0 alone when it is 0. Only the device reports
   * it; a write ignores it.
   */
  uint16_t sink_rotation_step;
} mxr_v2ip_ptp_messages_t;

/**
 * How a OneIP output mixes 5.1 and 7.1 PCM down to stereo, and whether it
 * does now.
 */
typedef struct {
  /**
   * When the output mixes down, an `MXR_V2IP_DOWNMIX_*` mode.
   */
  uint8_t mode;
  /**
   * How loud the mix is, an `MXR_V2IP_DOWNMIX_LEVEL_*`.
   */
  uint8_t level;
  /**
   * The percent the LFE channel is mixed in at, at most
   * `MXR_V2IP_DOWNMIX_LFE_MAX`; 0 leaves it out.
   */
  uint8_t lfe;
  /**
   * Whether the device has reported how it mixes since this client's own
   * last write. Only the device reports it; a write ignores it.
   */
  bool has_status;
  /**
   * Why the stream is or is not mixed down, as the device's own code;
   * meaningful only when `has_status` is set.
   */
  uint8_t state;
  /**
   * The stream's channels while it is mixed down, else 0; meaningful only
   * when `has_status` is set.
   */
  uint8_t channels;
} mxr_v2ip_downmix_t;

/**
 * A OneIP device's PTP settings, beside `mxr_v2ip_device_settings_t` rather
 * than in it so that struct keeps its size.
 *
 * Which of them the device has reported is in that struct's `valid`.
 */
typedef struct {
  /**
   * `MXR_V2IP_PTP_MODE_*`, when `valid` has `MXR_V2IP_SETTING_PTP_MODE`.
   */
  uint8_t mode;
  /**
   * The domain, at most `MXR_V2IP_PTP_DOMAIN_MAX`, when `valid` has
   * `MXR_V2IP_SETTING_PTP_DOMAIN`.
   */
  uint8_t domain;
  /**
   * The priority1 the device announces as a grandmaster, lower winning,
   * when `valid` has `MXR_V2IP_SETTING_PTP_PRIORITY1`.
   */
  uint8_t priority1;
} mxr_v2ip_ptp_settings_t;

/**
 * VLAN tagging on a OneIP device's uplink.
 *
 * Only the device knows what it runs, so this is what it reported about
 * itself. A change written to it is applied at once and carries
 * `MXR_V2IP_VLAN_PENDING` until the mesh controller confirms it; unconfirmed,
 * the device reverts it.
 */
typedef struct {
  /**
   * `MXR_V2IP_VLAN_*` bits.
   */
  uint16_t flags;
  /**
   * The VLAN id of the device's own traffic, 0 for untagged.
   */
  uint16_t device;
  /**
   * The VLAN id each downlink port carries, 0 to share the device's
   * untagged traffic: the SFP port, the UTP port with PoE, then the UTP
   * port.
   */
  uint16_t port[MXR_V2IP_VLAN_PORTS];
  /**
   * The port pinned as the uplink as 1 + its index in `port`, 0 to detect
   * it.
   */
  uint8_t uplink;
  /**
   * Reported by the device: the port in use as the uplink, as 1 + its
   * index in `port`.
   */
  uint8_t active_uplink;
  /**
   * Reported by the device: the seconds before a pending configuration is
   * reverted.
   */
  uint8_t revert_s;
} mxr_v2ip_vlan_t;

/**
 * A OneIP sink's test tone.
 */
typedef struct {
  /**
   * `MXR_V2IP_TONE_MODE_*`.
   */
  uint8_t mode;
  /**
   * The level, in dBFS, `MXR_V2IP_TONE_LEVEL_MIN` to 0.
   */
  int8_t level;
  /**
   * The channels it plays on, 1 to `MXR_V2IP_TONE_CHANNELS_MAX`; a line-up
   * tone needs 2 or more.
   */
  uint8_t channels;
  /**
   * The frequency, `MXR_V2IP_TONE_FREQ_MIN` to `MXR_V2IP_TONE_FREQ_MAX` Hz.
   */
  uint16_t freq;
  /**
   * The sample rate: 44100, 48000 or 96000 Hz.
   */
  uint32_t rate;
} mxr_v2ip_test_tone_t;

/**
 * A OneIP sink's lip-sync flash: a pattern frame is marked every `period`,
 * the frame `lead` after a mark flashes white, and a beep tone starts
 * `offset` sample periods after it.
 */
typedef struct {
  /**
   * Every this many pattern frames is marked, 0 for none.
   */
  uint16_t period;
  /**
   * The frame this many after a mark flashes; below `period`, or 0 without
   * one.
   */
  uint16_t lead;
  /**
   * Sample periods between a mark and the beep, at most
   * `MXR_V2IP_SYNC_OFFSET_MAX`.
   */
  uint32_t offset;
  /**
   * How long the beep lasts, `MXR_V2IP_SYNC_BEEP_MS_MIN` to
   * `MXR_V2IP_SYNC_BEEP_MS_MAX` ms.
   */
  uint16_t beep_ms;
} mxr_v2ip_test_sync_t;

/**
 * The output format to scale a OneIP sink to.
 *
 * Given as a depth and a colour space rather than as a packed signal-type
 * word, so a caller cannot send the "no depth" index a sink reports while it
 * has none configured - a value a sink decodes cleanly and then drops.
 *
 * `svd` must name a known video descriptor and may not be zero, `depth` must
 * be 8, 10 or 12, `colour` one of the `MXR_V2IP_COLOUR_*` values, and
 * `refresh` between `MXR_V2IP_SCALING_REFRESH_MIN` and
 * `MXR_V2IP_SCALING_REFRESH_MAX`. Each is checked before anything is sent.
 */
typedef struct {
  /**
   * The CTA-861 short video descriptor to output.
   */
  uint8_t svd;
  /**
   * Bit depth: 8, 10 or 12.
   */
  uint8_t depth;
  /**
   * One of the `MXR_V2IP_COLOUR_*` values.
   */
  uint8_t colour;
  /**
   * Refresh rate in Hz.
   */
  uint16_t refresh;
} mxr_v2ip_output_mode_t;

/**
 * Where a video-wall sink's window sits, and the picture it was measured
 * against.
 *
 * `pos_x` must be a multiple of `MXR_VIDEO_WALL_POS_ALIGN`, `width` a
 * multiple of `MXR_VIDEO_WALL_WIDTH_ALIGN`, both sides at least
 * `MXR_VIDEO_WALL_MIN_SIZE`, and the window must fit inside the raster it
 * names. `pos_y` and `height` have no alignment rule. A zero `width` or
 * `height` clears the wall and is checked against none of this.
 */
typedef struct {
  /**
   * Window origin, horizontal.
   */
  uint16_t pos_x;
  /**
   * Window origin, vertical.
   */
  uint16_t pos_y;
  /**
   * Window width, or zero to clear the wall.
   */
  uint16_t width;
  /**
   * Window height, or zero to clear the wall.
   */
  uint16_t height;
  /**
   * Active picture width the window was measured against.
   */
  uint16_t raster_w;
  /**
   * Active picture height the window was measured against.
   */
  uint16_t raster_h;
} mxr_video_wall_window_t;

/**
 * One setting of an overlay sync this client sends.
 *
 * `kind` picks which fields are read: a caption reads `font` to `text`, a
 * logo reads `logo`, `x` and `y`, and a background reads `colour`.
 */
typedef struct {
  /**
   * `MXR_OSD_SYNC_TYPE_*`.
   */
  uint8_t kind;
  /**
   * `MXR_OSD_SYNC_SIZE_*`: the output size it applies at.
   */
  uint8_t size;
  /**
   * The layers it applies to, a bit per layer.
   */
  uint16_t layers;
  /**
   * The fields it gives: `MXR_OSD_CAPTION_FIELD_*` for a caption,
   * `MXR_OSD_LOGO_FIELD_*` for a logo, and bit 0 for a background's
   * colour. A field given its default value goes back to the layout's.
   */
  uint16_t set;
  /**
   * A caption's font, null or empty for the layout's.
   */
  const char *font;
  /**
   * A caption's size, zero for the layout's.
   */
  uint16_t font_size;
  /**
   * The horizontal position, `INT16_MIN` for the layout's.
   */
  int16_t x;
  /**
   * The vertical position, `INT16_MIN` for the layout's.
   */
  int16_t y;
  /**
   * A caption's wrap width in pixels: -1 automatic, 0 none, -2 the
   * layout's.
   */
  int16_t wrap;
  /**
   * `MXR_OSD_CAPTION_ALIGN_*`.
   */
  uint8_t align;
  /**
   * `MXR_OSD_CAPTION_FORMAT_*`.
   */
  uint8_t format;
  /**
   * A caption's or background's colour as 0xRRGGBB, `UINT32_MAX` for the
   * layout's.
   */
  uint32_t colour;
  /**
   * A caption's text, null for none.
   */
  const char *text;
  /**
   * The logo shown: 0 the built-in one, -1 none, 1 to 4 a slot.
   */
  int8_t logo;
} mxr_osd_sync_entry_t;

/**
 * The logo image for one slot.
 */
typedef struct {
  /**
   * The PNG, null when `len` is zero.
   */
  const uint8_t *png;
  /**
   * Its size in bytes. Zero empties the slot.
   */
  size_t len;
  /**
   * The size it is shown at: 0 at its own pixels, 1 to 100 its longer
   * side as a percent of the large overlay.
   */
  uint8_t percent;
} mxr_osd_sync_image_t;

/**
 * How a unit last reported getting on with an overlay sync.
 */
typedef struct {
  /**
   * The sync it reports on, numbered by the source that sent it.
   */
  uint16_t seq;
  /**
   * `MXR_OSD_SYNC_STATE_*`.
   */
  uint8_t state;
  /**
   * The settings it wrote.
   */
  uint16_t written;
  /**
   * The settings it refused.
   */
  uint16_t refused;
  /**
   * Why it failed or refused any.
   */
  char reason[MXR_OSD_SYNC_REASON_LEN];
} mxr_osd_sync_report_t;

/**
 * What a device is, and what it is doing.
 */
typedef struct {
  /**
   * The device's identifier.
   */
  mxr_uid_t uid;
  /**
   * The name the device advertises.
   */
  char name[MXR_NAME_LEN];
  /**
   * Serial number.
   */
  char serial[MXR_SERIAL_LEN];
  /**
   * A friendly model name, derived from the advertised name and the bays
   * the device reports.
   */
  char model[MXR_MODEL_LEN];
  /**
   * Firmware version string from the hello frame.
   */
  char version[MXR_VERSION_LEN];
  /**
   * The highest protocol version the device can decode, or zero before it
   * has said. A command above it is refused rather than sent.
   */
  uint16_t supported_protocol;
  /**
   * What the device says it can do, as `MXR_FEATURE_*` bits.
   */
  uint32_t features;
  /**
   * The address the device was last heard from, empty when never.
   */
  char address[MXR_IP_STRING_LEN];
  /**
   * Online, offline, booting or rebooting.
   */
  mxr_device_status_t status;
  /**
   * Whether the device has been heard from recently enough to count as
   * present.
   */
  bool online;
  /**
   * Whether every part of the device's configuration has arrived.
   *
   * A device that withholds its link configuration is reported complete
   * fifteen seconds after it was discovered, and is asked for the rest up to
   * three times, a minute apart: an unreported link reads as no link, which
   * is what a link coming up later looks like anyway. Its bays, and a OneIP device's source list,
   * are waited for without limit - a caller names things after a bay, and a
   * name assigned to a placeholder outlives the frame that would have
   * corrected it. A management client has none of these to send and is
   * complete from its hello.
   */
  bool configuration_complete;
  /**
   * Whether the device's firmware initialises the configuration it
   * broadcasts.
   *
   * Firmware without it builds some frames over uninitialised stack, so
   * those fields carry noise rather than values: the scaling flags and,
   * behind a spuriously set valid bit, the scaling mode and refresh; bay
   * zero's addresses in the OneIP sources frame; and the padding beside the
   * remote-control target.
   */
  bool config_initialised;
  /**
   * The mesh master this device follows, zero when it is in no mesh.
   */
  mxr_uid_t mesh_master;
  /**
   * How many HDBaseT outputs this model has.
   */
  uint8_t hdbt_outputs;
  /**
   * Whether installation was marked complete.
   */
  mxr_tribool_t setup_done;
  /**
   * The installer identifier, or -1 when the device has not reported one.
   */
  int32_t installer_id;
  /**
   * Whether the device has reported a status about itself.
   */
  bool has_system_status;
  /**
   * The status code, meaningful only when `has_system_status` is set.
   */
  uint16_t system_status;
  /**
   * The status message, empty when there is none.
   */
  char system_message[MXR_MESSAGE_LEN];
  /**
   * How many temperatures `mxr_device_temperatures()` would return.
   */
  size_t temperature_count;
  /**
   * How many bays `mxr_device_bays()` would return.
   */
  size_t bay_count;
  /**
   * Whether the device has announced itself as a mesh controller.
   */
  bool has_mesh_controller_report;
  /**
   * Its priority as controller, lower winning; meaningful only when
   * `has_mesh_controller_report` is set.
   */
  uint16_t mesh_controller_priority;
  /**
   * The installer id its members take, zero for none; meaningful only when
   * `has_mesh_controller_report` is set.
   */
  uint16_t mesh_controller_installer;
  /**
   * The name exactly as the device announced it: the bytes of its hello's
   * name field up to the first NUL, NUL-terminated here. Empty before the
   * device has said, never substituted, and not necessarily UTF-8.
   */
  char raw_name[MXR_HELLO_FIELD_LEN];
  /**
   * The firmware version exactly as the device announced it, read as
   * `raw_name` is.
   */
  char raw_version[MXR_HELLO_FIELD_LEN];
  /**
   * The serial exactly as the device announced it, read as `raw_name` is.
   */
  char raw_serial[MXR_HELLO_FIELD_LEN];
  /**
   * Whether the device is online as a unit judges it: `online` is set, and
   * its bays have arrived since it was first heard, last announced a reboot
   * or last went offline - a OneIP device's with its source list, any
   * other's with its primary bay list. Until then a unit uses none of the
   * device's bays, links or routes.
   */
  bool bays_online;
  /**
   * Whether a frame from the device arrived by multicast within the last
   * two minutes, the frame that registered it excepted: one sent to a
   * multicast group, as a unit judges it, which on Linux is read from each
   * datagram and elsewhere from the endpoint that took it. Unknown before
   * the client has started, and on one running a single test endpoint
   * (`target_ip` in its config).
   */
  mxr_tribool_t multicast;
  /**
   * Whether the source hardware address of the device's hellos is known:
   * only a client that sets `capture_hello_mac` in its config captures it.
   */
  bool has_mac;
  /**
   * The source hardware address of the device's hellos, as a unit stores
   * it with each one it takes; meaningful only when `has_mac` is set.
   */
  uint8_t mac[6];
  /**
   * The IGMP querier the device's last uplink report names, as a unit
   * stores it; empty while it names none.
   */
  char igmp_querier[MXR_IP_STRING_LEN];
  /**
   * The device is a dedicated mesh controller, such as a router: it has
   * sent a `CONTROLLER_STATE` hello, which `mxr_controller_hello()` reads.
   */
  bool dedicated_controller;
  /**
   * The device's last membership report says it lost its settings, its
   * membership possibly with them; its controller adds it back.
   */
  bool mesh_membership_lost;
  /**
   * The membership token the device's last membership report carries,
   * zero for none: the one its controller gave it. A device before
   * protocol 0x35 reports none.
   */
  uint32_t mesh_membership_token;
} mxr_device_info_t;

/**
 * What a bay is, and what is connected to it.
 *
 * A mesh bay, a OneIP bay on one unit standing for another unit's input or
 * output (`is_local` false), reports that unit's own bay 0 in the same
 * direction. Only its identity is its own: `uid`, `port_name`, `bay_num`,
 * `features`, its direction, `is_local` and `v2ip_uid`, which names that
 * unit. Every change to that bay is reported for each mesh bay standing for
 * it as well.
 */
typedef struct {
  /**
   * How the bay is addressed.
   */
  mxr_bay_uid_t uid;
  /**
   * The name the device gives the port, such as `Output 1`.
   */
  char port_name[MXR_NAME_LEN];
  /**
   * The name the installer gave the bay, falling back to the port name.
   */
  char user_name[MXR_NAME_LEN];
  /**
   * The bay number the device's own API and topology use, which is not the
   * port number this library addresses it by.
   */
  uint8_t bay_num;
  /**
   * What the bay is wired for, as `MXR_BAY_*` bits.
   */
  uint32_t features;
  /**
   * Whether the bay takes a signal in.
   */
  bool is_input;
  /**
   * Whether the bay puts a signal out.
   */
  bool is_output;
  /**
   * Whether the bay carries audio and no video.
   */
  bool is_audio;
  /**
   * Whether the bay can decode Dolby.
   */
  bool has_dolby;
  /**
   * Whether the bay is on this device rather than reached through the mesh.
   */
  bool is_local;
  /**
   * The bay routed to this one for video, zero when unrouted.
   */
  mxr_bay_uid_t video_source;
  /**
   * The bay routed to this one for audio, which follows the video source
   * until the bay is told otherwise. Zero when unrouted.
   */
  mxr_bay_uid_t audio_source;
  /**
   * Power state of what is connected.
   */
  mxr_power_status_t power_status;
  /**
   * Whether the bay is hidden from the installation's user interface.
   */
  mxr_tribool_t hidden;
  /**
   * Whether the device reports the bay as faulty.
   */
  mxr_tribool_t faulty;
  /**
   * Whether the amplifier zone the bay drives is powered on.
   */
  mxr_tribool_t zone_powered;
  /**
   * Whether an HDBaseT link is up.
   */
  mxr_tribool_t hdbt_connected;
  /**
   * Whether a signal is present.
   */
  mxr_tribool_t signal_detected;
  /**
   * Whether hot-plug detect is asserted.
   */
  mxr_tribool_t hpd_detected;
  /**
   * Whether a CEC device answered.
   */
  mxr_tribool_t cec_detected;
  /**
   * Whether the bay's encoder is switched off.
   */
  mxr_tribool_t encoder_disabled;
  /**
   * Whether the bay's decoder is switched off.
   */
  mxr_tribool_t decoder_disabled;
  /**
   * The signal as the device describes it, empty when it has not.
   */
  char signal_type[MXR_SIGNAL_TYPE_LEN];
  /**
   * The signal format the device reports, packed. Read it with the
   * `mxr_signal_type_*` functions.
   */
  mxr_signal_type_t signal_mode;
  /**
   * Whether audio return is active, and over which connector.
   */
  mxr_arc_status_t arc;
  /**
   * Whether the bay has reported a volume.
   */
  bool has_volume;
  /**
   * The combined left/right volume percentage.
   */
  uint8_t volume;
  /**
   * Whether either channel is muted.
   */
  mxr_tribool_t muted;
  /**
   * Whether the bay has reported a remote-control type.
   */
  bool has_rc_type;
  /**
   * The kind of remote control attached, as the wire value.
   */
  uint8_t rc_type;
  /**
   * Whether the bay has reported an EDID profile.
   */
  bool has_edid_profile;
  /**
   * The EDID profile the bay presents.
   */
  uint16_t edid_profile;
  /**
   * The bay this one mirrors, zero when it mirrors nothing.
   */
  mxr_bay_uid_t mirror;
  /**
   * The audio endpoint this bay feeds, or -1 on a device without them.
   */
  int16_t audio_endpoint;
  /**
   * The bay on another device this one is linked to, zero when it is
   * linked to none or that bay is not yet known.
   *
   * The link is mesh configuration, not a route: it names the bay elsewhere
   * that belongs to this one, such as the amplifier zone carrying a OneIP
   * output's volume. `volume` is already read through it, and
   * `mxr_set_volume()` already writes through it.
   */
  mxr_bay_uid_t linked_bay;
  /**
   * The unit a OneIP bay stands for, zero when it maps to none.
   */
  mxr_uid_t v2ip_uid;
  /**
   * How many devices `mxr_bay_filtered()` would return.
   */
  size_t filtered_count;
  /**
   * Whether the device has sent the bay's status word.
   */
  bool has_status;
  /**
   * The bay's whole status word as the device last sent it, as
   * `MXR_BAY_STATUS_*` bits with the remote-control type in bits 16-19 and
   * the source's HDCP mode in bits 22-23; meaningful only when `has_status`
   * is set.
   */
  uint32_t status;
} mxr_bay_info_t;

/**
 * The signal a bay measures, beyond the description in
 * [`mxr_bay_info_t::signal_type`].
 *
 * **On a decoder's output bay the signal description is a snapshot of the
 * routed source, taken when that stream last started.** Nothing refreshes it
 * while the route holds, so a source that changes format in place leaves
 * `frame_rate`, `tmds_clock` and the bay's signal description all reading the
 * format from before the change. Re-routing the bay does resample them, unless
 * the newly selected source's record has not arrived yet - which leaves the
 * previous values standing rather than clearing them.
 *
 * The audio block is the exception: it describes the audio the output
 * receives, from the stream's own description while its sender gives one, and
 * the output reports a change in it with the picture unchanged.
 *
 * `status` and `scaling` are re-stamped on every scaling change too, so they
 * can be newer than the description beside them. `clock_rate` is computed from
 * the snapshot and carries its age despite sitting with them.
 *
 * **For a decoder's current input format, read the input bay it is routed to.**
 * That record is refreshed by the source's own reports, and it is the reason a
 * decoder's own output bay can disagree with the picture on the cable.
 */
typedef struct {
  /**
   * Frame rate in Hz, already corrected for a 1000/1001 clock.
   */
  double frame_rate;
  /**
   * TMDS clock rate in Hz.
   */
  uint32_t tmds_clock;
  /**
   * Video clock rate in Hz, computed rather than measured: the pixel clock of
   * `scaling` while the bay scales, and otherwise the signal description's
   * own, halved for 4:2:0 and scaled by colour depth.
   */
  uint32_t clock_rate;
  /**
   * The bay status word from the report's bay block.
   */
  uint32_t status;
  /**
   * The format the bay is scaling to, carrying none while it is not scaling.
   */
  mxr_signal_type_t scaling;
} mxr_signal_details_t;

/**
 * The audio a bay signal report describes.
 */
typedef struct {
  /**
   * How the stream is encoded: 0 unknown, 1 L-PCM, 2 high bit rate, 3
   * IEC 61937 (compressed audio in two-channel frames).
   */
  uint8_t format;
  /**
   * Channel count: the stream's, or the infoframe's where the stream
   * gives none, and 0 where neither does.
   */
  uint8_t channels;
  /**
   * Sample rate in Hz.
   */
  uint32_t sample_rate;
  /**
   * Whether the source sent a CTA-861 audio infoframe at all.
   *
   * Zero is a coding type a source can claim, so without this flag a source
   * that said nothing could not be told from one that claimed zero.
   */
  bool has_coding;
  /**
   * The coding type the source claims, meaningful only when `has_coding`
   * is set.
   */
  uint8_t coding;
} mxr_audio_details_t;

/**
 * One thing an input's source is showing, such as its channel name.
 *
 * Keys are open-ended: a driver for a new kind of source adds its own, so
 * pass on a key you do not know rather than drop it.
 */
typedef struct {
  /**
   * What the value is, such as `name` or `number`.
   */
  char key[MXR_BAY_CONTENT_KEY_LEN];
  /**
   * The value, as UTF-8 text.
   */
  char value[MXR_BAY_CONTENT_VALUE_LEN];
} mxr_bay_content_field_t;

/**
 * A unit a controller can have replaced: it has bays on the controller, it
 * is not the controller, and it is offline.
 */
typedef struct {
  /**
   * The unit.
   */
  mxr_uid_t uid;
  /**
   * Its `MXR_FEATURE_*` OneIP source, OneIP sink and multiviewer bits,
   * which a unit replacing it must have too.
   */
  uint32_t features;
  /**
   * Its first input bay on the controller, 0 when it has none.
   */
  uint16_t input;
  /**
   * Its first output bay on the controller, 0 when it has none.
   */
  uint16_t output;
  /**
   * The name of that input.
   */
  char input_name[MXR_MESH_REPLACE_NAME_LEN];
  /**
   * The name of that output.
   */
  char output_name[MXR_MESH_REPLACE_NAME_LEN];
} mxr_mesh_replace_unit_t;

/**
 * A unit this client can ask to replace, and who to ask.
 */
typedef struct {
  /**
   * The device that listed it, which `mxr_request_mesh_replace()` asks.
   */
  mxr_uid_t lister;
  /**
   * The unit is the lister's own controller, which is offline.
   */
  bool offline_controller;
  /**
   * The unit.
   */
  mxr_mesh_replace_unit_t unit;
} mxr_mesh_replaceable_t;

/**
 * The length and crc32 of the settings a unit keeps for its mesh, as it
 * announces them.
 */
typedef struct {
  /**
   * The settings' length in bytes, as they are carried.
   */
  uint16_t length;
  /**
   * The crc32 of those bytes.
   */
  uint32_t crc32;
  /**
   * The unit lost its settings and announces defaults.
   */
  bool lost;
} mxr_mesh_config_digest_t;

/**
 * Who sent a unit's kept settings; `mxr_mesh_config_settings()` reads the
 * settings themselves.
 */
typedef struct {
  /**
   * The device that sent them.
   */
  mxr_uid_t holder;
  /**
   * They are a copy `holder` keeps of the unit, not its own.
   */
  bool copy;
  /**
   * The unit lost its settings, and these are its defaults.
   */
  bool lost;
  /**
   * How many settings there are.
   */
  size_t count;
} mxr_mesh_config_t;

/**
 * One setting a unit keeps for its mesh: an application configuration name,
 * such as `led.status`, and its value as text.
 */
typedef struct {
  /**
   * The name, NUL-terminated.
   */
  char name[MXR_MESH_SETTING_LEN];
  /**
   * The value, NUL-terminated.
   */
  char value[MXR_MESH_SETTING_LEN];
} mxr_mesh_setting_t;

/**
 * One bay of a controller's numbering: the unit that owns it.
 */
typedef struct {
  /**
   * The unit that owns the bay.
   */
  mxr_uid_t unit;
  /**
   * The unit's `MXR_FEATURE_*` OneIP source, OneIP sink and multiviewer
   * bits as the sender knows them, 0 when it doesn't.
   */
  uint32_t features;
  /**
   * The bay number the controller gives it; 0 is the controller's own.
   */
  uint16_t bay;
  /**
   * An input, or else an output.
   */
  bool input;
} mxr_mesh_bay_t;

/**
 * One part of a dedicated controller's state, as its hello lists it.
 */
typedef struct {
  /**
   * The part's length in bytes.
   */
  uint32_t length;
  /**
   * The crc32 of the whole part.
   */
  uint32_t crc;
  /**
   * Which part: 0 the state, 1-4 the PNG of overlay logo slot N.
   */
  uint8_t part;
} mxr_controller_part_t;

/**
 * A dedicated controller's `CONTROLLER_STATE` hello.
 */
typedef struct {
  /**
   * The primary in the sender's state, all zero for none.
   */
  mxr_uid_t primary;
  /**
   * Raised on every change of the sender's state.
   */
  uint32_t generation;
  /**
   * The parts, `nb_parts` of them.
   */
  mxr_controller_part_t parts[MXR_CONTROLLER_PARTS_MAX];
  /**
   * `MXR_CONTROLLER_ROLE_*`.
   */
  uint8_t role;
  /**
   * How many of `parts` are listed.
   */
  uint8_t nb_parts;
} mxr_controller_hello_t;

/**
 * One part of this client's state, as `mxr_set_controller_parts()` takes it.
 */
typedef struct {
  /**
   * The bytes, `len` of them; null for none.
   */
  const uint8_t *bytes;
  /**
   * How many bytes `bytes` points at.
   */
  size_t len;
  /**
   * Which part: 0 the state, 1-4 the PNG of overlay logo slot N.
   */
  uint8_t part;
} mxr_controller_part_data_t;

/**
 * One field of a port's metadata, such as `device_type` set to
 * `Sony PlayStation 4`.
 *
 * A key is 1 to 31 characters of `A-Z`, `a-z`, `0-9`, `_` and `-`. A value
 * is UTF-8 here, and 1 to 255 characters of printable Latin-1 (U+0020 to
 * U+007E, U+00A0 to U+00FF), which the mesh carries one byte each.
 */
typedef struct {
  /**
   * The key, NUL-terminated.
   */
  char key[MXR_PORT_METADATA_KEY_LEN];
  /**
   * The value, NUL-terminated.
   */
  char value[MXR_PORT_METADATA_VALUE_LEN];
} mxr_port_metadata_field_t;

/**
 * One field of the port metadata this client holds, with the port it is
 * of: a unit's input or its output. A port's fields are consecutive rows,
 * in order.
 */
typedef struct {
  /**
   * The unit.
   */
  mxr_uid_t unit;
  /**
   * The unit's input, or else its output.
   */
  bool input;
  /**
   * The field.
   */
  mxr_port_metadata_field_t field;
} mxr_port_metadata_row_t;

/**
 * How a client finds the network.
 *
 * Zeroing the whole struct asks for the default: both endpoints a unit has,
 * the discovery group and the subnet broadcast address, on whichever
 * interface the host picks, which is the right answer on a machine with one
 * network and an arbitrary one on any other. A client always runs both.
 */
typedef struct {
  /**
   * For tests and development only: replaces both endpoints with one on
   * this address, so a test runs on a scratch group rather than a live
   * network. A production client leaves it null.
   */
  const char *target_ip;
  /**
   * For tests and development only: the port of the one endpoint
   * `target_ip` opens, zero meaning 8812. Ignored without it.
   */
  uint16_t port;
  /**
   * Selects the interface by address, as text. Null lets the host choose.
   *
   * It decides both which interface frames leave by and which one they are
   * accepted on. Getting it wrong on a multi-homed host fails one-sidedly:
   * devices are still discovered, because their broadcasts arrive by any
   * route, while every request this client sends leaves by the wrong
   * interface and is never answered.
   */
  const char *local_ip;
  /**
   * Selects the interface by name, taking precedence over `local_ip`.
   *
   * An interface with no address of its own - a tagged VLAN - can be named
   * only this way, and only on Linux.
   */
  const char *interface;
  /**
   * The name this client advertises to devices. Null means a default.
   */
  const char *name;
  /**
   * This client's identifier, in the form `mxr_uid_to_string()` writes.
   *
   * Null loads it from `uid_path`, generating and storing one on first run.
   * It must be stable across restarts, or every peer counts each run as a
   * new client.
   *
   * `mxr_uid_to_string()`: crate::mxr_uid_to_string
   */
  const char *uid;
  /**
   * Where the identifier is kept. Null means `.mxr-uid` in the user's home
   * directory.
   */
  const char *uid_path;
  /**
   * The TCP port units fetch an overlay sync's logo images from. Zero
   * picks a free one when the first sync with images is sent.
   */
  uint16_t logo_port;
  /**
   * The serial number this client advertises, at most 15 bytes. Null means
   * `P9SN00000000`. A unit takes every other serial starting `P9SN0000` as
   * a default serial, which a `mesh_device` must not announce.
   */
  const char *serial;
  /**
   * The firmware version this client advertises. Null means this library's
   * version.
   */
  const char *version;
  /**
   * Announce this client as a mesh device rather than a management
   * application: mesh support instead of management, which is what a mesh
   * takes as a member and can hand its controller role to. Units then take
   * writes from it only while they follow it as their controller. Units
   * count a mesh device without bays as a member only when `serial` is not
   * a default one: `P9SN00000000`, or one that does not start `P9SN0000`.
   */
  bool mesh_device;
  /**
   * Read the source hardware address of every hello into the `mac` of
   * `mxr_device_info_t`, as a unit stores it. A UDP socket never sees that
   * address, so this opens a packet socket taking a copy of every IPv4
   * frame on every interface, which `mxr_remote_start()` fails without.
   * Linux only, and it needs `CAP_NET_RAW`.
   */
  bool capture_hello_mac;
  /**
   * Announce this client as a dedicated mesh controller, one without bays
   * of its own such as a router: it sends a `CONTROLLER_STATE` hello after
   * its hello to every unit, at most every 10 s, and at once when
   * `mxr_set_controller_role()` or `mxr_set_controller_parts()` changes
   * it.
   */
  bool dedicated_controller;
  /**
   * Take overlay syncs as a unit does: the hello announces
   * `MXR_FEATURE_OSD_SYNC`, for which a source sends this client a sync of
   * its own. `mxr_request_osd_sync()` and `mxr_request_osd_settings()` ask
   * for a sync and its settings, which arrive at `on_device_update` (read
   * with `mxr_osd_sync()`) and `on_osd_sync_setting_received`.
   */
  bool osd_sync;
} mxr_config_t;

/**
 * Names only the device the event concerns.
 */
typedef void (*mxr_device_cb)(void *userdata, mxr_uid_t device);

/**
 * Names only the bay the event concerns.
 */
typedef void (*mxr_bay_cb)(void *userdata, mxr_bay_uid_t bay);

/**
 * Names a device and a flag.
 */
typedef void (*mxr_device_bool_cb)(void *userdata, mxr_uid_t device, bool value);

/**
 * Names a device, a status code and a message.
 */
typedef void (*mxr_system_status_cb)(void *userdata,
                                     mxr_uid_t device,
                                     uint16_t status,
                                     const char *message);

/**
 * Names a device and a second device.
 */
typedef void (*mxr_device_uid_cb)(void *userdata, mxr_uid_t device, mxr_uid_t other);

/**
 * Names a device and a 16-bit value.
 */
typedef void (*mxr_device_u16_cb)(void *userdata, mxr_uid_t device, uint16_t value);

/**
 * A command addressed to a multiviewer.
 *
 * The parameters are raw: the opcode belongs to the multiviewer module rather
 * than to MatrixOS, so there is no firmware source here to pin per-sub-command
 * field semantics against.
 */
typedef struct {
  /**
   * The multiviewer being addressed.
   */
  mxr_uid_t target;
  /**
   * The sub-opcode. A value this library has no name for still arrives.
   */
  uint8_t op;
  /**
   * Everything after the envelope, borrowed for the call.
   */
  const uint8_t *params;
  /**
   * Length of `params`.
   */
  size_t params_len;
} mxr_multiviewer_command_t;

/**
 * Carries a multiviewer command.
 */
typedef void (*mxr_multiviewer_command_cb)(void *userdata,
                                           mxr_uid_t device,
                                           const mxr_multiviewer_command_t *command);

/**
 * Which source endpoint an audio sink endpoint was switched to.
 */
typedef struct {
  /**
   * The device whose endpoint is being listened to.
   */
  mxr_uid_t source_uid;
  /**
   * The endpoint being listened to.
   */
  uint16_t source_id;
  /**
   * The device doing the listening.
   */
  mxr_uid_t target_uid;
  /**
   * The endpoint doing the listening.
   */
  uint16_t target_id;
} mxr_audio_change_source_t;

/**
 * Carries an audio input selection.
 */
typedef void (*mxr_audio_select_cb)(void *userdata,
                                    mxr_uid_t device,
                                    const mxr_audio_change_source_t *change);

/**
 * Names a device, one of its audio endpoints, and a flag.
 */
typedef void (*mxr_endpoint_bool_cb)(void *userdata, mxr_uid_t device, uint16_t endpoint, bool value);

/**
 * Names a device, one of its audio endpoints, and a 32-bit value.
 */
typedef void (*mxr_endpoint_u32_cb)(void *userdata,
                                    mxr_uid_t device,
                                    uint16_t endpoint,
                                    uint32_t value);

/**
 * Asks a device, addressed by serial, to switch a sink.
 */
typedef struct {
  /**
   * Serial of the device to act on, borrowed for the call.
   */
  const char *serial;
  /**
   * Output bay to switch.
   */
  uint16_t sink_bay;
  /**
   * Source bay to switch it to.
   */
  uint16_t source_bay;
  /**
   * Whether to skip the power-on commands that normally accompany a switch.
   */
  bool no_power_on;
  /**
   * Set when the request routes audio only.
   */
  bool audio_only;
} mxr_set_route_request_t;

/**
 * Carries a request addressed to a device.
 */
typedef void (*mxr_set_route_cb)(void *userdata,
                                 mxr_uid_t device,
                                 const mxr_set_route_request_t *request);

/**
 * Asks one device for its EDID.
 */
typedef struct {
  /**
   * The device being asked.
   */
  mxr_uid_t target;
  /**
   * Whether the sink's EDID is wanted rather than the source's.
   */
  bool output;
} mxr_edid_request_t;

/**
 * Carries a request for a device's EDID.
 */
typedef void (*mxr_edid_request_cb)(void *userdata,
                                    mxr_uid_t device,
                                    const mxr_edid_request_t *request);

/**
 * One EDID block from a device's reply.
 */
typedef struct {
  /**
   * True for a sink's EDID, false for a source's.
   */
  bool output;
  /**
   * A base block plus one extension block, borrowed for the call.
   */
  const uint8_t *data;
  /**
   * Length of `data`, normally 256.
   */
  size_t data_len;
} mxr_edid_record_t;

/**
 * Carries one EDID block a device replied with.
 */
typedef void (*mxr_edid_record_cb)(void *userdata, mxr_uid_t device, const mxr_edid_record_t *record);

/**
 * Asks a device to rename one of its bays.
 */
typedef struct {
  /**
   * The device to act on.
   */
  mxr_uid_t target;
  /**
   * The bay to rename.
   */
  uint16_t port;
  /**
   * The new name, borrowed for the call.
   */
  const char *name;
} mxr_bay_name_change_t;

/**
 * Carries a request to rename a bay.
 */
typedef void (*mxr_bay_name_change_cb)(void *userdata,
                                       mxr_uid_t device,
                                       const mxr_bay_name_change_t *change);

/**
 * Asks a device to switch its input EDID profile.
 */
typedef struct {
  /**
   * The device to act on.
   */
  mxr_uid_t target;
  /**
   * The profile to switch to.
   */
  uint16_t profile;
} mxr_edid_profile_change_t;

/**
 * Carries a request to switch an EDID profile.
 */
typedef void (*mxr_edid_profile_change_cb)(void *userdata,
                                           mxr_uid_t device,
                                           const mxr_edid_profile_change_t *change);

/**
 * Asks peers to factory-reset.
 */
typedef struct {
  /**
   * Set by the broadcast form, which targets every peer.
   */
  bool all;
  /**
   * The one device addressed, zero when `all` is set.
   */
  mxr_uid_t target;
} mxr_factory_reset_request_t;

/**
 * Carries a factory-reset request.
 */
typedef void (*mxr_factory_reset_cb)(void *userdata,
                                     mxr_uid_t device,
                                     const mxr_factory_reset_request_t *request);

/**
 * Asks a sink to enter or leave power save.
 */
typedef struct {
  /**
   * The sink to act on, zero on the broadcast form.
   */
  mxr_uid_t target;
  /**
   * Whether power save is being entered.
   */
  bool enabled;
} mxr_power_save_request_t;

/**
 * Carries a power-save request.
 */
typedef void (*mxr_power_save_cb)(void *userdata,
                                  mxr_uid_t device,
                                  const mxr_power_save_request_t *request);

/**
 * Asks one device to send a remote-control key on a bay.
 */
typedef struct {
  /**
   * The device to act on.
   */
  mxr_uid_t target;
  /**
   * Bay in the target's own numbering, which is not a port number.
   */
  uint16_t local_bay;
  /**
   * The key to send.
   */
  uint16_t key;
} mxr_key_transmit_request_t;

/**
 * Carries a request to send a remote-control key.
 */
typedef void (*mxr_key_transmit_cb)(void *userdata,
                                    mxr_uid_t device,
                                    const mxr_key_transmit_request_t *request);

/**
 * Asks one device to perform a remote-control action.
 */
typedef struct {
  /**
   * The device to act on.
   */
  mxr_uid_t target;
  /**
   * Bay in the target's own numbering, which is not a port number.
   */
  uint16_t local_bay;
  /**
   * The action to perform.
   */
  uint16_t action;
} mxr_action_transmit_request_t;

/**
 * Carries a request to perform a remote-control action.
 */
typedef void (*mxr_action_transmit_cb)(void *userdata,
                                       mxr_uid_t device,
                                       const mxr_action_transmit_request_t *request);

/**
 * The metadata shared by the raw-IR capture and transmit frames.
 */
typedef struct {
  /**
   * Tick length of the timing values.
   */
  uint16_t timer_resolution;
  /**
   * Carrier frequency in Hz.
   */
  uint16_t frequency;
  /**
   * Number of timing values that follow.
   */
  uint16_t nb_timings;
  /**
   * Index at which the repeat section starts.
   */
  uint16_t repeat_offset;
  /**
   * Capture status.
   */
  uint8_t status;
} mxr_ir_meta_t;

/**
 * Asks one device to blast raw IR on one of its local bays.
 */
typedef struct {
  /**
   * The device to act on.
   */
  mxr_uid_t target;
  /**
   * Bay mode in the target's own numbering, which is not a port number.
   */
  uint8_t local_mode;
  /**
   * Bay number in the target's own numbering, which is not a port number.
   */
  uint8_t local_bay;
  /**
   * Sender clock at send time.
   */
  uint32_t timestamp;
  /**
   * Metadata for the timings.
   */
  mxr_ir_meta_t meta;
  /**
   * The raw on/off timing blob, borrowed for the call.
   */
  const uint8_t *timings;
  /**
   * Length of `timings`.
   */
  size_t timings_len;
} mxr_ir_transmit_request_t;

/**
 * Carries a request to blast raw infrared.
 */
typedef void (*mxr_ir_transmit_cb)(void *userdata,
                                   mxr_uid_t device,
                                   const mxr_ir_transmit_request_t *request);

/**
 * Adds multicast groups to, or removes them from, the mesh-wide list that
 * automatic address assignment avoids.
 */
typedef struct {
  /**
   * The groups, four bytes each in network order, borrowed for the call.
   */
  const uint8_t *groups;
  /**
   * How many groups `groups` holds.
   */
  size_t groups_len;
  /**
   * Whether they are being added rather than removed.
   */
  bool registered;
} mxr_blacklist_change_t;

/**
 * Carries a blacklist change.
 */
typedef void (*mxr_blacklist_cb)(void *userdata,
                                 mxr_uid_t device,
                                 const mxr_blacklist_change_t *change);

/**
 * Asks one sink to crop its source to a wall window.
 *
 * The window replaces the sink's outright: a zero width or height is the wire
 * spelling of "clear the wall and show the full frame", not of "unset". A
 * revert carries no window, and the geometry in it means nothing.
 */
typedef struct {
  /**
   * The sink to act on.
   */
  mxr_uid_t target;
  /**
   * Window origin, horizontal.
   */
  uint16_t pos_x;
  /**
   * Window origin, vertical.
   */
  uint16_t pos_y;
  /**
   * Window width.
   */
  uint16_t width;
  /**
   * Window height.
   */
  uint16_t height;
  /**
   * Active picture width the window was authored against.
   */
  uint16_t raster_w;
  /**
   * Active picture height the window was authored against.
   */
  uint16_t raster_h;
  /**
   * 0 preview, 1 store, 2 revert.
   */
  uint8_t op;
} mxr_video_wall_command_t;

/**
 * Carries a video wall command.
 */
typedef void (*mxr_video_wall_cb)(void *userdata,
                                  mxr_uid_t device,
                                  const mxr_video_wall_command_t *command);

/**
 * Names a bay and another bay, the zero device standing for none.
 */
typedef void (*mxr_bay_bay_cb)(void *userdata, mxr_bay_uid_t bay, mxr_bay_uid_t other);

/**
 * Names a bay, its combined volume percentage and its mute state.
 */
typedef void (*mxr_volume_cb)(void *userdata, mxr_bay_uid_t bay, uint8_t volume, mxr_tribool_t muted);

/**
 * Names a bay and the power state of what is connected to it.
 */
typedef void (*mxr_power_cb)(void *userdata, mxr_bay_uid_t bay, mxr_power_status_t power);

/**
 * Names a bay and a string, borrowed for the call.
 */
typedef void (*mxr_bay_str_cb)(void *userdata, mxr_bay_uid_t bay, const char *value);

/**
 * Names a bay and a flag.
 */
typedef void (*mxr_bay_bool_cb)(void *userdata, mxr_bay_uid_t bay, bool value);

/**
 * Names a bay and its audio return channel.
 */
typedef void (*mxr_arc_cb)(void *userdata, mxr_bay_uid_t bay, mxr_arc_status_t arc);

/**
 * Names a bay and a 16-bit value.
 */
typedef void (*mxr_bay_u16_cb)(void *userdata, mxr_bay_uid_t bay, uint16_t value);

/**
 * Names a bay and an 8-bit value.
 */
typedef void (*mxr_bay_u8_cb)(void *userdata, mxr_bay_uid_t bay, uint8_t value);

/**
 * Raw IR captured on a bay of the sending device.
 */
typedef struct {
  /**
   * Sender clock at capture time.
   */
  uint32_t timestamp;
  /**
   * Sender clock at the last signal change.
   */
  uint32_t last_change;
  /**
   * Metadata for the timings.
   */
  mxr_ir_meta_t meta;
  /**
   * The raw on/off timing blob, borrowed for the call.
   */
  const uint8_t *timings;
  /**
   * Length of `timings`.
   */
  size_t timings_len;
} mxr_ir_capture_t;

/**
 * Carries raw infrared captured on a bay.
 */
typedef void (*mxr_ir_capture_cb)(void *userdata, mxr_bay_uid_t bay, const mxr_ir_capture_t *capture);

/**
 * Names a bay and the link that was made to it.
 */
typedef void (*mxr_bay_linked_cb)(void *userdata,
                                  mxr_bay_uid_t bay,
                                  const char *linked_serial,
                                  const char *bay_name,
                                  uint32_t features);

/**
 * Names a bay and the link that was removed from it.
 */
typedef void (*mxr_bay_unlinked_cb)(void *userdata,
                                    mxr_bay_uid_t bay,
                                    const char *linked_serial,
                                    const char *bay_name);

/**
 * Carries a mesh operation a device sent.
 */
typedef void (*mxr_mesh_operation_cb)(void *userdata,
                                      mxr_uid_t device,
                                      const mxr_mesh_operation_t *operation);

/**
 * One setting of an overlay sync, sent to the unit `target` names.
 */
typedef struct {
  /**
   * The sync it belongs to, numbered by its source.
   */
  uint16_t seq;
  /**
   * The unit it is for.
   */
  mxr_uid_t target;
  /**
   * Its place in the sync, below `records`.
   */
  uint16_t index;
  /**
   * How many settings the sync has.
   */
  uint16_t records;
  /**
   * The setting, as `mxr_send_osd_sync()` takes it, its strings borrowed
   * for the call.
   */
  mxr_osd_sync_entry_t entry;
} mxr_osd_sync_setting_t;

/**
 * Names a device and a setting of an overlay sync it sent.
 */
typedef void (*mxr_osd_sync_setting_cb)(void *userdata,
                                        mxr_uid_t device,
                                        const mxr_osd_sync_setting_t *setting);

/**
 * Names a device, a part of its state and the generation, with the part's
 * bytes, borrowed for the call.
 */
typedef void (*mxr_controller_part_cb)(void *userdata,
                                       mxr_uid_t device,
                                       uint8_t part,
                                       uint32_t generation,
                                       const uint8_t *bytes,
                                       size_t len);

/**
 * Names a device, a part of its state and the generation a pull of it was for.
 */
typedef void (*mxr_controller_part_failed_cb)(void *userdata,
                                              mxr_uid_t device,
                                              uint8_t part,
                                              uint32_t generation);

/**
 * What to call when something happens.
 *
 * Zero the whole struct and fill in only what is wanted: a null member drops
 * its event. `userdata` is whatever was passed to
 * `mxr_remote_new()` and is never examined here.
 */
typedef struct {
  /**
   * Fires after every device-level event below.
   */
  mxr_device_cb on_device_update;
  /**
   * Fires after every bay-level event below.
   */
  mxr_bay_cb on_bay_update;
  /**
   * The device's configuration changed.
   */
  mxr_device_cb on_device_config_changed;
  /**
   * The device has reported every part of its configuration.
   */
  mxr_device_cb on_device_config_complete;
  /**
   * The device started or stopped answering.
   */
  mxr_device_bool_cb on_device_online_changed;
  /**
   * The device reported new temperatures; read them with
   * `mxr_device_temperatures()`.
   */
  mxr_device_cb on_device_temperature_changed;
  /**
   * A firmware component reported its version; read it with
   * `mxr_device_firmware()`.
   */
  mxr_device_cb on_firmware_version_changed;
  /**
   * The device reported a status about itself.
   */
  mxr_system_status_cb on_system_status_changed;
  /**
   * A network port reported its link state; read it with
   * `mxr_network_status()`.
   */
  mxr_device_cb on_network_status_changed;
  /**
   * The device reported OneIP statistics; read them with
   * `mxr_v2ip_stats()`.
   */
  mxr_device_cb on_v2ip_stats_changed;
  /**
   * The streams the device's source bays advertise changed; read them with
   * `mxr_v2ip_sources()`.
   */
  mxr_device_cb on_v2ip_sources_changed;
  /**
   * The device's OneIP encoder configuration changed; read it with
   * `mxr_v2ip_details()`.
   */
  mxr_device_cb on_v2ip_details_changed;
  /**
   * The streams the device's sink is subscribed to changed; read them with
   * `mxr_v2ip_sink()`.
   *
   * A route request addressed to the device fires this as soon as it is
   * seen, so this reports what the mesh now believes rather than what the
   * device confirmed - it acknowledges nothing, and only its own
   * configuration report, sent on its own schedule, settles a route.
   */
  mxr_device_cb on_v2ip_sink_changed;
  /**
   * A multiviewer reported its state; read it with
   * `mxr_multiviewer_status()`.
   */
  mxr_device_cb on_multiviewer_status_changed;
  /**
   * The device reported its audio endpoint tree; read it with
   * `mxr_audio_endpoints()`.
   */
  mxr_device_cb on_audio_endpoints_changed;
  /**
   * The device reported its mesh master.
   */
  mxr_device_uid_cb on_mesh_master_changed;
  /**
   * The device reported its view of the mesh topology; read it with
   * `mxr_topology()`.
   */
  mxr_device_cb on_topology_changed;
  /**
   * A ProAmp8 reported its Dolby settings, or whether it restores its
   * volumes on startup; read them with `mxr_dolby_settings()` and
   * `mxr_amp_volume_backup()`.
   */
  mxr_device_cb on_amp_dolby_settings_changed;
  /**
   * Installer setup was completed or cleared.
   */
  mxr_device_bool_cb on_setup_status_changed;
  /**
   * The installer identifier changed.
   */
  mxr_device_u16_cb on_installer_id_changed;
  /**
   * The sink was told to show a window; read it with
   * `mxr_v2ip_tiling()`.
   */
  mxr_device_cb on_tiling_changed;
  /**
   * The device reported what its video processor supports; read it with
   * `mxr_v2ip_features()`.
   */
  mxr_device_cb on_v2ip_features_changed;
  /**
   * A source bay's remote-control configuration changed; read it with
   * `mxr_rc_settings()`.
   */
  mxr_device_cb on_rc_settings_changed;
  /**
   * A OneIP device was linked to a remote peer.
   */
  mxr_device_uid_cb on_v2ip_link_changed;
  /**
   * A multiviewer command arrived.
   */
  mxr_multiviewer_command_cb on_multiviewer_command;
  /**
   * Management asked the device to route a source endpoint to one of its
   * sink endpoints.
   */
  mxr_audio_select_cb on_audio_select_input;
  /**
   * Management asked the device to mute or unmute one of its endpoints.
   */
  mxr_endpoint_bool_cb on_audio_endpoint_mute;
  /**
   * Management asked the device to set one of its endpoints' trigger.
   */
  mxr_endpoint_bool_cb on_audio_endpoint_trigger;
  /**
   * Management asked the device to set one of its endpoints' volume, which
   * no unit acts on.
   */
  mxr_endpoint_u32_cb on_audio_endpoint_volume;
  /**
   * A peer asked this client, or every device, to announce itself.
   */
  mxr_device_cb on_discover_request;
  /**
   * A peer asked a device to switch a sink.
   */
  mxr_set_route_cb on_set_route_requested;
  /**
   * A peer asked a device for its EDID.
   */
  mxr_edid_request_cb on_edid_requested;
  /**
   * A device answered with its EDID.
   */
  mxr_edid_record_cb on_edid_received;
  /**
   * Management asked a device to rename a bay. An empty name, which asks
   * the bay's owner to reset it to its default, is reported only when this
   * client owns the bay.
   */
  mxr_bay_name_change_cb on_bay_name_change_requested;
  /**
   * A peer asked a device to switch its EDID profile. One for this client
   * is reported only from management: the controller it follows, or a
   * management application.
   */
  mxr_edid_profile_change_cb on_edid_profile_change_requested;
  /**
   * A peer asked a device to reboot. The second identifier is the device
   * being asked, which is not always the sender, or zero when every unit
   * is asked. One for this client or every unit is reported only from
   * management: the controller this client follows, or a management
   * application.
   */
  mxr_device_uid_cb on_reboot_requested;
  /**
   * A peer asked devices to factory-reset. One for this client or every
   * unit is reported only from management, as for `on_reboot_requested`.
   */
  mxr_factory_reset_cb on_factory_reset_requested;
  /**
   * A device told every unit to check for new firmware now.
   */
  mxr_device_cb on_monitoring_pulse;
  /**
   * Management asked every unit to upgrade its FPGA: the controller this
   * client follows, or a management application.
   */
  mxr_device_cb on_upgrade_fpga_requested;
  /**
   * A peer asked a device to re-detect its bays.
   */
  mxr_device_cb on_detect_bays_requested;
  /**
   * A peer asked a sink to enter or leave power save. One for this client
   * or every unit is reported only from management, as for
   * `on_reboot_requested`.
   */
  mxr_power_save_cb on_power_save_requested;
  /**
   * A peer asked a device to send a remote-control key.
   */
  mxr_key_transmit_cb on_key_transmit_requested;
  /**
   * A peer asked a device to perform a remote-control action.
   */
  mxr_action_transmit_cb on_action_transmit_requested;
  /**
   * A peer asked a device to blast raw infrared.
   */
  mxr_ir_transmit_cb on_ir_transmit_requested;
  /**
   * Multicast groups were added to or removed from the list automatic
   * address assignment avoids.
   */
  mxr_blacklist_cb on_blacklist_changed;
  /**
   * A video wall command arrived.
   */
  mxr_video_wall_cb on_video_wall_command;
  /**
   * A bay was seen for the first time.
   */
  mxr_bay_cb on_bay_registered;
  /**
   * The bay's routed video source changed, zero when it was unrouted.
   */
  mxr_bay_bay_cb on_video_source_changed;
  /**
   * The bay's routed audio source changed, zero when it was unrouted.
   */
  mxr_bay_bay_cb on_audio_source_changed;
  /**
   * The bay's volume or mute state changed.
   */
  mxr_volume_cb on_volume_changed;
  /**
   * The attached device's power state changed.
   */
  mxr_power_cb on_power_changed;
  /**
   * The bay was renamed.
   */
  mxr_bay_str_cb on_name_changed;
  /**
   * A signal appeared or disappeared.
   */
  mxr_bay_bool_cb on_signal_detected_changed;
  /**
   * The bay started or stopped reporting a fault.
   */
  mxr_bay_bool_cb on_faulty_changed;
  /**
   * The bay was hidden or shown.
   */
  mxr_bay_bool_cb on_hidden_changed;
  /**
   * The amplifier zone the bay drives was powered on or off.
   */
  mxr_bay_bool_cb on_zone_powered_changed;
  /**
   * The HDBaseT link came up or went down.
   */
  mxr_bay_bool_cb on_hdbt_connected_changed;
  /**
   * The signal format description changed.
   */
  mxr_bay_str_cb on_signal_type_changed;
  /**
   * Hot-plug detect was asserted or released.
   */
  mxr_bay_bool_cb on_hpd_detected_changed;
  /**
   * A CEC device answered or stopped answering.
   */
  mxr_bay_bool_cb on_cec_detected_changed;
  /**
   * The audio return channel changed.
   */
  mxr_arc_cb on_arc_changed;
  /**
   * The input's EDID profile changed.
   */
  mxr_bay_u16_cb on_edid_profile_changed;
  /**
   * The input's remote-control type changed.
   */
  mxr_bay_u8_cb on_rc_type_changed;
  /**
   * A remote-control key was pressed on the bay.
   */
  mxr_bay_u16_cb on_key_pressed;
  /**
   * A remote-control action was received on the bay.
   */
  mxr_bay_u16_cb on_action_received;
  /**
   * The bay started or stopped mirroring another output, zero when it
   * stopped.
   */
  mxr_bay_bay_cb on_mirror_status_changed;
  /**
   * A ProAmp8 zone's settings changed; read them with
   * `mxr_bay_amp_settings()`.
   */
  mxr_bay_cb on_amp_zone_settings_changed;
  /**
   * A volume step was requested on the bay.
   */
  mxr_bay_bool_cb on_volume_step;
  /**
   * The bay reported its audio clip level, zero when clipping ended.
   * Called for every report, repeats included; `mxr_bay_clip_level()`
   * reads the level held.
   */
  mxr_bay_u8_cb on_audio_clip;
  /**
   * Raw infrared was captured on the bay.
   */
  mxr_ir_capture_cb on_ir_captured;
  /**
   * The devices filtered out of this sink's picker changed; read them with
   * `mxr_bay_filtered()`.
   */
  mxr_bay_cb on_filtered_devices_changed;
  /**
   * The audio endpoint the bay carries changed.
   */
  mxr_bay_u8_cb on_audio_endpoint_changed;
  /**
   * The bay's OneIP encoder was enabled or disabled.
   */
  mxr_bay_bool_cb on_encoder_disabled_changed;
  /**
   * The bay's OneIP decoder was enabled or disabled.
   */
  mxr_bay_bool_cb on_decoder_disabled_changed;
  /**
   * The bay was linked to a bay on another device. Both ends are told, so
   * both fire: `bay_name` names the bay whose link record changed, which is
   * this bay on the device that reported the change and the far bay on its
   * peer.
   */
  mxr_bay_linked_cb on_bay_linked;
  /**
   * The bay's link to another device was removed. The arguments describe
   * the link that went, and mean what they do on `on_bay_linked`.
   */
  mxr_bay_unlinked_cb on_bay_unlinked;
  /**
   * The device announced itself as a mesh controller differently; read it
   * with `mxr_device_info()`.
   */
  mxr_device_cb on_mesh_controller_report_changed;
  /**
   * The device sent a mesh operation other than a membership report, which
   * `on_mesh_master_changed` covers, or a controller report, which
   * `on_mesh_controller_report_changed` covers.
   */
  mxr_mesh_operation_cb on_mesh_operation_received;
  /**
   * The device was forgotten, as a unit forgets one: nothing was heard
   * from it for three times the silence that takes it offline. It is no
   * longer listed, and a hello from it later registers it as a new device.
   */
  mxr_device_cb on_device_unregistered;
  /**
   * The device sent one setting of an overlay sync: management to any
   * unit, or the source of a sync this client asks the settings of
   * (`mxr_request_osd_settings()`) to this client.
   */
  mxr_osd_sync_setting_cb on_osd_sync_setting_received;
  /**
   * A part of the device's state that `mxr_pull_controller_part()` asked
   * for arrived whole, its crc32 matching. `bytes` is borrowed for the
   * call.
   */
  mxr_controller_part_cb on_controller_part_received;
  /**
   * A pull of a part of the device's state ended without it: the device no
   * longer holds that generation, sent a part other than the one asked
   * for, went offline, or sent nothing through ten asks in a row.
   */
  mxr_controller_part_failed_cb on_controller_part_failed;
} mxr_callbacks_t;

/**
 * One device's place in the tree a unit lists its registry as.
 */
typedef struct {
  /**
   * The device, or this client itself.
   */
  mxr_uid_t uid;
  /**
   * How deep it sits: zero at the root, one under a device whose topology
   * report listed it, and so on.
   */
  uint32_t depth;
} mxr_device_tree_entry_t;

/**
 * Transmitter stream statistics.
 */
typedef struct {
  /**
   * Video packets sent.
   */
  uint32_t video;
  /**
   * Audio packets sent.
   */
  uint32_t audio;
  /**
   * Ancillary-data packets sent.
   */
  uint32_t anc;
  /**
   * Times the stream went down.
   */
  uint32_t stream_down;
  /**
   * Transmit overflows.
   */
  uint32_t overflow;
} mxr_v2ip_tx_stats_t;

/**
 * Receiver stream statistics.
 */
typedef struct {
  /**
   * Video packets received.
   */
  uint32_t video_total;
  /**
   * Video packets dropped.
   */
  uint32_t video_dropped;
  /**
   * Video sequence errors.
   */
  uint32_t video_seq_errors;
  /**
   * Watchdog timeouts.
   */
  uint32_t wdt_timeout;
  /**
   * Audio packets received.
   */
  uint32_t audio_total;
  /**
   * Audio packets dropped.
   */
  uint32_t audio_dropped;
  /**
   * Audio sequence errors.
   */
  uint32_t audio_seq_errors;
  /**
   * Ancillary-data packets received.
   */
  uint32_t anc_total;
  /**
   * Ancillary-data packets dropped.
   */
  uint32_t anc_dropped;
  /**
   * Ancillary-data sequence errors.
   */
  uint32_t anc_seq_errors;
  /**
   * The decoder's health state: 0 unknown, 1 healthy, 2 bad, 3 starting.
   *
   * Only healthy and bad are verdicts. Reading failure as "not healthy"
   * counts a decoder that is merely coming up as one that failed, which is
   * what every sink reports for a moment after a route change.
   */
  uint8_t decoder_state;
} mxr_v2ip_rx_stats_t;

/**
 * What a sink's decoder recovered from the codestream it is being given.
 *
 * This is what the decoder understood, read ahead of the scaler: the geometry
 * is unrounded and is not what the display is being sent. Every field but
 * `detail` is zero unless `detail` is `MXR_V2IP_DECODER_ANSWERED`.
 *
 * `detail` follows the sink being configured rather than the sink being
 * enabled, so a sink that is switched off still reports - as reason 10, or
 * from an older sender as reason 1, which is the same reading a sink whose
 * source has died produces. Nothing here answers whether a sink is enabled.
 *
 * Colour depth is absent on purpose and will stay absent: the video processor
 * answers that from a driver constant rather than from the codestream, so
 * there is no reading to carry. Assert depth at the encoder's input bay
 * instead.
 */
typedef struct {
  /**
   * Which of the three states this report is in.
   */
  mxr_v2ip_decoder_detail_t detail;
  /**
   * The primary cause of the state the decoder is in, by the sender's own
   * names: 0 OK, 1 NO_PACKETS, 2 PACKETS_DEGRADED, 3 NO_FORMAT, 4
   * FORMAT_MISMATCH, 5 FORMAT_REJECTED, 6 DECODER_BLOCKED, 7
   * SWITCH_PENDING, 8 PTP_UNLOCKED, 9 TX_BRIDGE_UNLOCKED, 10 IDLE.
   * Firmware adds causes, so an unrecognised value is passed through as it
   * arrived.
   *
   * The primary cause only, and the numbers are identities rather than
   * ranks: several causes can be true at once and a fixed priority order in
   * the firmware decides which lands here. Classify on `flags`, which
   * carries all of them; a test against this field asks which cause won
   * instead. Reason 10 is the exception and is read here: it outranks the
   * whole word, and testing it first is what stops a switched-off sink
   * being reported as broken. Reason 9 is the one most often hidden here —
   * see `flags`.
   *
   * A pending switch is a step in an operation someone asked for rather
   * than a fault, and PTP unlocked costs audio alone: audio cannot enable
   * and the picture is unaffected, so reporting it as a fault puts an
   * overlay over a good picture. Reason 10 says the sink is switched off,
   * and carries no implication about `width` and `height`: those are read
   * before any cause is decided, so a switched-off sink still detecting a
   * codestream reports a real geometry. An older sender reports reason 1
   * for the same sink, so an absent reason 10 is not evidence a sink is
   * enabled - nothing here answers that, which comes from
   * `mxr_v2ip_details()` or the device's HTTP status.
   */
  uint8_t reason;
  /**
   * The converter watchdog is holding the stream back.
   */
  bool blocking;
  /**
   * The recovered picture width, and 0 when none was recovered.
   */
  uint16_t width;
  /**
   * The recovered picture height, and 0 when none was recovered.
   */
  uint16_t height;
  /**
   * The recovered colour space: 0 RGB, 1 YCbCr 4:4:4, 2 YCbCr 4:2:2,
   * 3 YCbCr 4:2:0, 255 the decoder cannot name it.
   *
   * No value here means "no signal": a decoder with nothing to decode
   * reports 0, which is indistinguishable from a real RGB reading. A zero
   * `width` or `height` is what says the decoder recovered nothing - which
   * is not the same as the sink being switched off, and does not imply it. The 255
   * is its own value rather than the 0xF a signal report uses for an
   * unknown colour space.
   */
  uint16_t format;
  /**
   * How many readings the sink has stored. Monotonic, wrapping at 65535
   * after some 36 hours, and never reset.
   *
   * A sink reads its video processor every two seconds and reports every
   * second, so roughly every other report repeats a reading already seen:
   * a frame arriving says nothing about how fresh the values in it are.
   * This counter moves only when a reading is stored, so a processor that
   * stopped answering leaves it still rather than implying a refresh.
   *
   * After pointing a sink at something else, wait for this to advance by
   * two before trusting the geometry. It ticks when a reply lands rather
   * than when a query is sent, so the first tick can carry an answer the
   * processor read fractionally before the switch; the second cannot,
   * because at most one query is outstanding at a time.
   */
  uint16_t updates;
  /**
   * Every cause that applies, as bit N for reason N, where `reason` carries
   * the primary one. Bit 0 is cleared by the sender, so an empty word means
   * nothing beyond the primary cause applies.
   *
   * This is what to classify on, once reason 10 has been ruled out. That
   * cause outranks the whole word and leaves the bits below it set - a sink
   * switched off while running keeps the bits the decoder genuinely saw on
   * the way down - so a fault mask over `flags` reports a deliberately
   * disabled sink as broken.
   *
   * A cause that is true can be missing from
   * `reason` and present here: reason 9, the pipeline rebuilding after the
   * transmitter bridge stayed unlocked, sits below every input-side cause,
   * so a pipeline restarting in a loop shows an input-side cause in
   * `reason` and bit 9 here alone - always, rather than briefly. Bit 9
   * needs a sustained five seconds to appear at all, and sustained across
   * reports it means a restart loop rather than one event, because the
   * sender's debounce restarts each time it elapses.
   *
   * Reasons 3 and 4 are the two arms of one decision and never appear
   * together.
   */
  uint32_t flags;
  /**
   * How many times the converter watchdog has triggered.
   */
  uint32_t blocked_count;
} mxr_v2ip_decoder_t;

/**
 * A device's OneIP statistics, cumulative and over the last minute.
 */
typedef struct {
  /**
   * Transmit totals since boot.
   */
  mxr_v2ip_tx_stats_t tx;
  /**
   * Transmit counts over the last minute.
   */
  mxr_v2ip_tx_stats_t tx_per_minute;
  /**
   * Receive totals since boot.
   */
  mxr_v2ip_rx_stats_t rx;
  /**
   * Receive counts over the last minute.
   */
  mxr_v2ip_rx_stats_t rx_per_minute;
  /**
   * What the sink's decoder recovered from the codestream it is decoding.
   */
  mxr_v2ip_decoder_t decoder;
} mxr_v2ip_stats_t;

/**
 * One multicast stream address.
 */
typedef struct {
  /**
   * Which stream this address is for.
   */
  mxr_stream_kind_t kind;
  /**
   * The multicast group, as a dotted quad.
   */
  char ip[MXR_IP_STRING_LEN];
  /**
   * The destination UDP port.
   */
  uint16_t port;
  /**
   * Whether this carries a usable address: a multicast group and a non-zero
   * port, both. A slot a device has not filled in is not an error, so this
   * is what separates an address from an empty slot.
   */
  bool valid;
} mxr_stream_source_t;

/**
 * A OneIP device's own encoder configuration.
 */
typedef struct {
  /**
   * The video stream this device sources.
   */
  mxr_stream_source_t video;
  /**
   * The audio stream this device sources.
   */
  mxr_stream_source_t audio;
  /**
   * The ancillary-data stream this device sources.
   */
  mxr_stream_source_t anc;
  /**
   * The audio-return stream this device sources.
   */
  mxr_stream_source_t arc;
  /**
   * Encoder rate in units of 10Mb/s, or -1 when no rate has been reported.
   */
  int16_t tx_rate;
  /**
   * DSCP marking for the video stream, or -1 when unmarked.
   */
  int16_t dscp_video;
  /**
   * DSCP marking for the audio stream, or -1 when unmarked.
   */
  int16_t dscp_audio;
  /**
   * DSCP marking for the ancillary-data stream, or -1 when unmarked.
   */
  int16_t dscp_anc;
  /**
   * The signal type the output scales to.
   */
  uint16_t scaling_mode;
  /**
   * Refresh rate in Hz.
   */
  uint16_t scaling_refresh;
  /**
   * `MXR_SCALING_FLAG_*` bits. Bits outside those are undefined and are not
   * reliably zero: firmware predating the fix builds this frame over an
   * uninitialised stack local.
   */
  uint8_t scaling_flags;
} mxr_v2ip_details_t;

/**
 * The streams one OneIP source advertises.
 */
typedef struct {
  /**
   * The originating device, zero when it is not known.
   */
  mxr_uid_t uid;
  /**
   * The video stream.
   */
  mxr_stream_source_t video;
  /**
   * The audio stream.
   */
  mxr_stream_source_t audio;
  /**
   * The ancillary-data stream.
   */
  mxr_stream_source_t anc;
  /**
   * Whether an audio-return stream is advertised.
   */
  bool has_arc;
  /**
   * The audio-return stream, meaningful only when `has_arc` is set.
   */
  mxr_stream_source_t arc;
} mxr_stream_sources_t;

/**
 * The streams a OneIP sink is subscribed to.
 *
 * **Addresses that read as unset mean "no route, or the sink could not work
 * one out" - never "definitely not subscribed".** This is the one part of a
 * device configuration with no validity marker of its own, so a sender with
 * nothing to say sends zeros and every receiver stores them. A sender leaves
 * it empty whenever its own stream configuration does not resolve, which
 * covers more than having no route: a selected source whose record has not
 * arrived yet, the state after a restart at either end, missing audio bay
 * configuration, or a stream failing its validity check.
 *
 * Expect it rather than guard against it. Any scaling change makes the device
 * rebuild and rebroadcast this block - so the empty reading turns up most
 * often during exactly the no-signal troubleshooting that prompted the change.
 * A device's periodic report puts a real route back within a minute of it
 * having one, so a reader that needs certainty should wait one out rather than
 * treat the first empty reading as an answer.
 *
 * Only the device's own report sets this. A controller writing another
 * device's configuration sends the block zeroed, and that frame is ignored.
 */
typedef struct {
  /**
   * The streams the sink subscribes to.
   */
  mxr_stream_sources_t addresses;
  /**
   * Whether the sender reported a resolved audio format.
   */
  bool has_audio_format;
  /**
   * The audio format, meaningful only when `has_audio_format` is set.
   */
  mxr_audio_format_t audio_format;
} mxr_v2ip_sink_t;

/**
 * The time zone a device announces for its mesh. An empty name and rule mean
 * the controller has none, and the devices keep UTC.
 */
typedef struct {
  /**
   * The IANA name, such as `Europe/Amsterdam`.
   */
  char zone[MXR_TIME_ZONE_NAME_LEN];
  /**
   * The POSIX TZ rule the devices keep time by.
   */
  char rule[MXR_TIME_ZONE_RULE_LEN];
} mxr_time_zone_t;

/**
 * A unit's health and IP configuration, as it last reported them.
 * Addresses are dotted quads.
 */
typedef struct {
  /**
   * `MXR_UNIT_*` bits.
   */
  uint32_t flags;
  /**
   * Seconds since the unit booted.
   */
  uint32_t uptime;
  /**
   * How often the unit has booted, when `flags` has `MXR_UNIT_BOOT_COUNT`.
   */
  uint32_t boot_count;
  /**
   * How often the unit has rebooted.
   */
  uint32_t reboot_count;
  /**
   * The encoder's health, a mask of the unit's encoder status bits.
   */
  uint32_t encoder_health;
  /**
   * The decoder's health, a mask of the unit's decoder status and state
   * bits.
   */
  uint32_t decoder_health;
  /**
   * The address in use.
   */
  char ip[MXR_IP_STRING_LEN];
  /**
   * The netmask in use.
   */
  char netmask[MXR_IP_STRING_LEN];
  /**
   * The gateway in use.
   */
  char gateway[MXR_IP_STRING_LEN];
  /**
   * The primary DNS server in use.
   */
  char dns1[MXR_IP_STRING_LEN];
  /**
   * The secondary DNS server in use.
   */
  char dns2[MXR_IP_STRING_LEN];
  /**
   * The fan speed in RPM, when `flags` has `MXR_UNIT_FAN_SPEED`.
   */
  uint16_t fan_rpm;
  /**
   * The fan duty cycle, in percent.
   */
  uint8_t fan_duty;
  /**
   * The unit's system status.
   */
  uint8_t status;
  /**
   * Seconds before a pending IP configuration is reverted.
   */
  uint8_t net_revert_s;
  /**
   * How many of `temperatures` are reported.
   */
  uint8_t nb_temperatures;
  /**
   * Temperatures, in degrees Celsius.
   */
  int8_t temperatures[MXR_UNIT_MAX_TEMPERATURES];
  /**
   * The message of the current system status.
   */
  char status_message[MXR_UNIT_STATUS_MESSAGE_LEN];
} mxr_unit_status_t;

/**
 * What a OneIP output plays from a session description, as it last reported
 * it. The stream's fields are zero while it plays none.
 */
typedef struct {
  /**
   * `MXR_V2IP_SDP_FLAG_*` bits.
   */
  uint8_t flags;
  /**
   * What the output shows while it plays audio alone.
   */
  uint8_t screen;
  /**
   * `MXR_V2IP_SDP_ENCODING_*`.
   */
  uint8_t encoding;
  /**
   * The channel count.
   */
  uint8_t channels;
  /**
   * The RTP payload type.
   */
  uint8_t payload_type;
  /**
   * `MXR_V2IP_SDP_MEDIA_CLOCK_*`.
   */
  uint8_t media_clock;
  /**
   * `MXR_V2IP_SDP_REF_CLOCK_*`.
   */
  uint8_t ref_clock;
  /**
   * `MXR_V2IP_SDP_CLOCK_MODE_*`, with `MXR_V2IP_SDP_FLAG_CLOCK`.
   */
  uint8_t clock_mode;
  /**
   * `MXR_V2IP_SDP_CLOCK_STATE_*`, with `MXR_V2IP_SDP_FLAG_CLOCK`.
   */
  uint8_t clock_state;
  /**
   * The destination UDP port.
   */
  uint16_t port;
  /**
   * The sample rate, in Hz.
   */
  uint32_t rate_hz;
  /**
   * The media clock offset.
   */
  uint32_t media_clock_offset;
  /**
   * The multicast group, as a dotted quad.
   */
  char group[MXR_IP_STRING_LEN];
  /**
   * The session name.
   */
  char name[MXR_V2IP_SDP_NAME_LEN];
  /**
   * The channel grouping it plays, empty without one.
   */
  char layout[MXR_V2IP_SDP_LAYOUT_LEN];
} mxr_v2ip_sink_sdp_t;

/**
 * How one of a OneIP source unit's streams is encrypted: the values of its
 * session description's `a=privacy` and `a=extmap` attributes. The key
 * itself never travels: every unit of a mesh holds the same one. This
 * library holds no key and decrypts nothing.
 */
typedef struct {
  /**
   * The stream's destination address, as a dotted quad.
   */
  char group[MXR_IP_STRING_LEN];
  /**
   * The stream's UDP port.
   */
  uint16_t port;
  /**
   * Steps whenever the parameters change.
   */
  uint8_t version;
  /**
   * Whether the stream is encrypted. Without it the stream goes out in the
   * clear, and the fields below mean nothing.
   */
  bool on;
  /**
   * The RTP header extension id of the full IV counter.
   */
  uint8_t full_id;
  /**
   * The RTP header extension id of the short IV counter.
   */
  uint8_t short_id;
  /**
   * The initialisation vector.
   */
  uint8_t iv[8];
  /**
   * The key generator.
   */
  uint8_t key_generator[16];
  /**
   * Names the mesh's key. A receiver holding another drops the stream.
   */
  uint8_t key_id[8];
  /**
   * The key version.
   */
  uint32_t key_version;
} mxr_v2ip_privacy_stream_t;

/**
 * How a OneIP source unit's streams are encrypted, as it last reported it.
 */
typedef struct {
  /**
   * The video stream.
   */
  mxr_v2ip_privacy_stream_t video;
  /**
   * The audio stream.
   */
  mxr_v2ip_privacy_stream_t audio;
  /**
   * The ancillary data stream.
   */
  mxr_v2ip_privacy_stream_t anc;
} mxr_v2ip_privacy_t;

/**
 * One logo slot, as an overlay sync describes it.
 */
typedef struct {
  /**
   * The PNG's size in bytes; zero empties the slot.
   */
  uint32_t bytes;
  /**
   * The PNG's CRC-32.
   */
  uint32_t crc32;
  /**
   * The size it is shown at, in percent.
   */
  uint8_t percent;
} mxr_osd_sync_slot_t;

/**
 * The overlay sync a management unit last sent.
 */
typedef struct {
  /**
   * The sync's number at its source.
   */
  uint16_t seq;
  /**
   * The unit it is for, or zero for every unit.
   */
  mxr_uid_t target;
  /**
   * `MXR_OSD_SYNC_WHAT_*` bits.
   */
  uint8_t what;
  /**
   * The source's HTTP port, zero meaning 80.
   */
  uint16_t http_port;
  /**
   * The source's address as a dotted quad, `0.0.0.0` meaning the
   * sender's.
   */
  char source_ip[MXR_IP_STRING_LEN];
  /**
   * How many settings follow.
   */
  uint16_t records;
  /**
   * The logo slots, filled when `what` has
   * `MXR_OSD_SYNC_WHAT_LOGO_SLOTS` and zero otherwise. A unit fetches a
   * slot whose size or CRC differs from
   * `http://source_ip:http_port/osd-sync/slotN.png`, N being 1 to 4.
   */
  mxr_osd_sync_slot_t slots[MXR_OSD_SYNC_SLOTS];
} mxr_osd_sync_t;

/**
 * The message on a unit's output, as the unit last reported it.
 */
typedef struct {
  /**
   * `MXR_OSD_MESSAGE_*` bits. Without `MXR_OSD_MESSAGE_SET` the other
   * fields are empty.
   */
  uint8_t flags;
  /**
   * The logo shown with it: 0 the built-in logo, -1 none, 1 to 5 a slot.
   */
  int8_t logo;
  /**
   * `MXR_OSD_MESSAGE_PRIORITY_*`.
   */
  uint8_t priority;
  /**
   * Its markup.
   */
  char text[MXR_OSD_MESSAGE_TEXT_LEN];
} mxr_osd_message_t;

/**
 * What a unit offers at each power save level.
 */
typedef struct {
  /**
   * `MXR_UNIT_POWER_SAVE_*` bits of each level, `level[i]` for
   * `MXR_V2IP_POWER_SAVE_LEVEL_*` i + 1. All zero for a unit that predates
   * them.
   */
  uint8_t level[MXR_UNIT_POWER_SAVE_LEVELS];
} mxr_unit_power_save_t;

/**
 * A OneIP device's PTP state, as it reported it about itself.
 */
typedef struct {
  /**
   * `MXR_V2IP_PTP_*` bits.
   */
  uint8_t flags;
  /**
   * `MXR_V2IP_PTP_MODE_*` the video processor runs.
   */
  uint8_t mode;
  /**
   * The domain the video processor runs in.
   */
  uint8_t domain;
  /**
   * The IEEE 1588 portState.
   */
  uint8_t port_state;
  /**
   * `MXR_V2IP_PTP_LOCK_*`.
   */
  uint8_t lock;
  /**
   * The device's own clock identity.
   */
  uint8_t clock_identity[8];
  /**
   * The clock identity of the grandmaster the device runs on, all zero
   * while it runs on none.
   */
  uint8_t grandmaster_identity[8];
} mxr_v2ip_ptp_t;

/**
 * The test card a OneIP sink last reported. The counters run free and wrap.
 */
typedef struct {
  /**
   * `MXR_V2IP_TESTCARD_*` bits.
   */
  uint8_t flags;
  /**
   * `MXR_V2IP_TEST_PATTERN_*`.
   */
  uint8_t pattern;
  /**
   * The colour of a flat pattern, `0xRRGGBB`.
   */
  uint32_t colour;
  /**
   * The tone.
   */
  mxr_v2ip_test_tone_t tone;
  /**
   * The lip-sync flash.
   */
  mxr_v2ip_test_sync_t sync;
  /**
   * Pattern frames sent.
   */
  uint32_t frames;
  /**
   * Sample periods since the tone started.
   */
  uint32_t periods;
  /**
   * Lip-sync marks the tone has seen.
   */
  uint32_t marks;
} mxr_v2ip_testcard_t;

/**
 * What a multiviewer reports about itself.
 */
typedef struct {
  /**
   * The multiviewer.
   */
  mxr_uid_t uid;
  /**
   * The source device mapped to each input.
   */
  mxr_uid_t mappings[MXR_MULTIVIEWER_INPUTS];
  /**
   * The MCU firmware version.
   */
  char mcu_version[MXR_NAME_LEN];
  /**
   * The scaler firmware version.
   */
  char scaler_version[MXR_NAME_LEN];
  /**
   * The view mode the hardware reports, which is its own numbering rather
   * than `view_mode`'s.
   */
  uint8_t hw_view_mode;
  /**
   * The window layout.
   */
  uint8_t view_mode;
  /**
   * Which corner the picture-in-picture window sits in.
   */
  uint8_t pip_position;
  /**
   * The size of the picture-in-picture window.
   */
  uint8_t pip_size;
  /**
   * The output resolution.
   */
  uint8_t output_mode;
  /**
   * The HDCP mode.
   */
  uint8_t hdcp_mode;
  /**
   * The IT content flag.
   */
  uint8_t output_itc;
  /**
   * The EDID presented to sources.
   */
  uint8_t edid_template;
  /**
   * How a two, three or four screen layout is arranged: 1 large, 2 small,
   * 0 in a single or picture-in-picture layout or while the hardware has
   * not said.
   */
  uint8_t screen_mode;
  /**
   * How a source is fitted into its window.
   */
  uint8_t aspect_ratio;
  /**
   * Whether automatic source switching is on.
   */
  uint8_t auto_switch;
  /**
   * Which window the audio is taken from.
   */
  uint8_t audio_source;
  /**
   * Whether a volume has been reported.
   */
  bool has_audio_volume;
  /**
   * The output volume.
   */
  uint8_t audio_volume;
  /**
   * Whether the output is muted.
   */
  uint8_t audio_muted;
  /**
   * The source shown in each window.
   */
  uint8_t video_sources[MXR_MULTIVIEWER_INPUTS];
  /**
   * Which window remote control is forwarded to.
   */
  uint8_t remote_control;
} mxr_multiviewer_status_t;

/**
 * A ProAmp8's Dolby settings.
 */
typedef struct {
  /**
   * 0 = standard, 1 = 3-zone Dolby, 2 = 4-zone Dolby.
   */
  uint8_t mode;
  /**
   * Whether PCM is up-mixed to 5.1 rather than passed through.
   */
  bool pcm_upmix;
  /**
   * Whether a Dolby stream was detected.
   */
  bool dolby_detected;
  /**
   * Whether up-mixing is currently running.
   */
  bool pcm_upmix_active;
} mxr_dolby_settings_t;

/**
 * The diagnostic result for one UTP cable pair.
 */
typedef struct {
  /**
   * Whether the pair is wired with normal polarity.
   */
  bool polarity;
  /**
   * Which pair this describes.
   */
  uint8_t pair;
  /**
   * Measured skew.
   */
  uint32_t skew;
  /**
   * Measured length.
   */
  uint32_t length;
} mxr_cable_status_t;

/**
 * The link state and diagnostics of one network port.
 */
typedef struct {
  /**
   * Port number.
   */
  uint16_t port;
  /**
   * Port name.
   */
  char name[MXR_NAME_LEN];
  /**
   * Negotiated link speed.
   */
  uint8_t link_speed;
  /**
   * Whether the link negotiated full duplex.
   */
  bool link_full_duplex;
  /**
   * The port's own address, empty when it has not reported one.
   */
  char ip[MXR_IP_STRING_LEN];
  /**
   * The IGMP querier the port sees, empty when it sees none.
   */
  char querier[MXR_IP_STRING_LEN];
  /**
   * Whether the port reported a hardware address.
   */
  bool has_mac_address;
  /**
   * The hardware address, meaningful only when `has_mac_address` is set.
   */
  uint8_t mac_address[6];
  /**
   * Whether the port reported link errors.
   */
  bool has_errors;
  /**
   * Input errors.
   */
  bool in_error;
  /**
   * Input frame check errors.
   */
  bool in_fcs_error;
  /**
   * Input collisions.
   */
  bool in_collision;
  /**
   * Deferred transmissions.
   */
  bool out_deferred;
  /**
   * Excessive transmissions.
   */
  bool out_excessive;
  /**
   * Polarity errors.
   */
  bool polarity_error;
  /**
   * Skew warning.
   */
  bool skew_warning;
  /**
   * Length warning.
   */
  bool length_warning;
  /**
   * Whether the port reported a virtual cable test.
   */
  bool has_vct_status;
  /**
   * Whether each pair raised a warning, meaningful only when
   * `has_vct_status` is set.
   */
  bool vct_warning[MXR_UTP_PAIRS];
  /**
   * How many entries of `cable_status` the port filled in.
   */
  size_t cable_status_count;
  /**
   * Cable diagnostics per pair.
   */
  mxr_cable_status_t cable_status[MXR_UTP_PAIRS];
} mxr_network_port_t;

/**
 * One device a unit found behind its switch ports, in its topology report.
 */
typedef struct {
  /**
   * The device this entry describes.
   */
  mxr_uid_t uid;
  /**
   * The sender's switch ports this device's MAC address was learnt on, one
   * bit per port.
   */
  uint32_t mask;
} mxr_topology_entry_t;

/**
 * One firmware component a device reports.
 */
typedef struct {
  /**
   * Which component this describes: 0 the unit's firmware, 1 the video
   * processor's FPGA image, 2 its RTOS image, 3 its loader image, 4 the
   * unit's bootloader.
   */
  uint8_t firmware_type;
  /**
   * When the image was built or installed, in seconds since the Unix epoch,
   * or 0 when it carries no time.
   */
  uint32_t timestamp;
  /**
   * Checksum of the image.
   */
  uint32_t hash;
  /**
   * Human-readable version string.
   */
  char version[MXR_VERSION_LEN];
} mxr_firmware_version_t;

/**
 * One node of a device's audio tree.
 */
typedef struct {
  /**
   * The endpoint's identifier on its device.
   */
  uint8_t id;
  /**
   * What the endpoint can do, as `MXR_AUDIO_*` bits.
   */
  uint32_t features;
  /**
   * Whether the endpoint carries a stream address.
   */
  bool has_address;
  /**
   * The stream address, meaningful only when `has_address` is set.
   */
  mxr_stream_source_t address;
  /**
   * The endpoint this one hangs off, or -1 at a root.
   */
  int16_t parent;
  /**
   * How many children this endpoint has; read them with
   * `mxr_audio_endpoint_children()`.
   */
  size_t child_count;
  /**
   * Whether the device reported which inputs are selectable.
   */
  bool has_inputs_available;
  /**
   * Bitmask of the endpoints this one may be switched to.
   */
  uint32_t inputs_available;
  /**
   * Whether the device reported which input is selected.
   */
  bool has_inputs_routed;
  /**
   * Bitmask of the endpoint this one is listening to.
   */
  uint32_t inputs_routed;
  /**
   * The device at the other end of the link, zero when unlinked.
   */
  mxr_uid_t linked_device;
  /**
   * The endpoint at the other end of the link, or -1 when unlinked.
   */
  int16_t linked_endpoint;
} mxr_audio_endpoint_t;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * This library's version, as `MAJOR.MINOR.PATCH`.
 *
 * The returned pointer is static and always valid.
 */
const char *mxr_version(void);

/**
 * Why the last call on this thread failed, or an empty string.
 *
 * The text is owned by the library and is replaced by the next failure on
 * this thread, so a caller that keeps it copies it first. It describes the
 * failure; the result code classifies it, and only the code should be
 * branched on.
 *
 * Never returns null.
 */
const char *mxr_last_error(void);

/**
 * Reports whether `uid` is the empty identifier.
 *
 * The protocol uses it wherever a device could be named and is not, so this
 * is the test for "no device" rather than a comparison against a constant.
 */
bool mxr_uid_is_zero(mxr_uid_t uid);

/**
 * Writes `uid` as dotted hex into `out`, which needs
 * [`MXR_UID_STRING_LEN`] bytes.
 *
 * # Safety
 *
 * `out` points at `cap` writable bytes.
 */
mxr_result_t mxr_uid_to_string(mxr_uid_t uid, char *out, size_t cap);

/**
 * Reads a uid: the dotted-hex form `mxr_uid_to_string()` writes, or 32
 * hex digits without dots, the 16 bytes in wire order.
 *
 * # Safety
 *
 * `text` points at a NUL-terminated string and `out` at a writable
 * [`mxr_uid_t`].
 */
mxr_result_t mxr_uid_from_string(const char *text, mxr_uid_t *out);

/**
 * The remote-control type a bay status word carries in bits 16-19.
 */
uint8_t mxr_bay_status_rc_type(uint32_t status);

/**
 * The HDCP version a bay status word carries in bits 22-23.
 */
uint8_t mxr_bay_status_hdcp(uint32_t status);

/**
 * The CTA-861 short video descriptor, zero when the signal is not HDMI.
 */
uint8_t mxr_signal_type_svd(mxr_signal_type_t signal_type);

/**
 * The colour space: 0 RGB, 1 4:4:4, 2 4:2:2, 3 4:2:0.
 */
uint8_t mxr_signal_type_colour_space(mxr_signal_type_t signal_type);

/**
 * Whether the frame rate carries a 1000/1001 clock.
 */
bool mxr_signal_type_non_integer(mxr_signal_type_t signal_type);

/**
 * The bit depth in bits per component, zero where the word names none.
 *
 * The field on the wire is an index into a table of four depths, so it is not
 * the depth: a signal at 12 bits reads 3 there. This converts it.
 */
uint8_t mxr_signal_type_bpp(mxr_signal_type_t signal_type);

/**
 * The raw bit-depth index, for a caller that wants the wire value.
 *
 * See `mxr_signal_type_bpp()` for the depth it stands for.
 */
uint8_t mxr_signal_type_bpp_index(mxr_signal_type_t signal_type);

/**
 * Whether the word names a signal format at all.
 *
 * A bay with nothing configured says so two ways: a sender that zeroes the
 * word and stamps the unset bit-depth index, and one that writes a plain
 * zero. Neither is a format, and the svd and colour space beside them are not
 * answers either - both read as zero, which is what this word says for "not
 * HDMI" and "RGB" when it is set.
 */
bool mxr_signal_type_is_set(mxr_signal_type_t signal_type);

/**
 * Routes a OneIP sink's video to the stream a source port advertises.
 *
 * The sink's audio then follows the video: a separate audio route is
 * dropped, so route audio after video to keep them apart. A unit below
 * protocol 0x27 is routed the source's audio stream instead, as some of
 * those route no audio for "follow the video".
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_select_video_source(const mxr_remote_t *remote,
                                     mxr_bay_uid_t sink,
                                     uint16_t source_port);

/**
 * Routes a OneIP sink's audio to the stream a source port advertises,
 * leaving its video where it is.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_select_audio_source(const mxr_remote_t *remote,
                                     mxr_bay_uid_t sink,
                                     uint16_t source_port);

/**
 * Routes a OneIP sink unit to the streams a source unit advertises for its
 * own input, as a mesh controller does, whether or not the sink lists the
 * source.
 *
 * A non-zero `audio` takes the audio from that unit's own input in the same
 * frame; a zero one has the audio follow the video, as for
 * `mxr_select_video_source()`. `power_on` has the sink power its display on
 * with the switch. `MXR_ERR_NOT_FOUND` for a unit not heard
 * from, `MXR_ERR_UNSUPPORTED` for a sink that is not a OneIP output or a
 * source without an input of its own, and `MXR_ERR_NOT_REPORTED` before a
 * source has reported its streams.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_route_v2ip_unit(const mxr_remote_t *remote,
                                 mxr_uid_t sink,
                                 mxr_uid_t video,
                                 mxr_uid_t audio,
                                 bool power_on);

/**
 * Routes a OneIP sink unit to a source unit's own video, with the audio
 * return group `arc_owner` reported for its output as the audio, as a mesh
 * controller sends a route whose audio is an output. `power_on` has the sink
 * power its display on with the switch.
 *
 * Such a route plays no audio: the sink resolves the group to `arc_owner`'s
 * audio return, on 50023, but audio return is compiled out of OneIP
 * firmware. It is sent as a controller sends it all the same.
 *
 * `MXR_ERR_NOT_FOUND` for a unit not heard from, `MXR_ERR_UNSUPPORTED` for a
 * sink that is not a OneIP output or a source without an input of its own,
 * and `MXR_ERR_NOT_REPORTED` before the source has reported its streams or
 * `arc_owner` a usable audio return group.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_route_v2ip_unit_with_arc(const mxr_remote_t *remote,
                                          mxr_uid_t sink,
                                          mxr_uid_t video,
                                          mxr_uid_t arc_owner,
                                          bool power_on);

/**
 * Unroutes a OneIP sink unit, as a mesh controller does: the frame names no
 * streams. `MXR_ERR_NOT_FOUND` for a unit not heard from and
 * `MXR_ERR_UNSUPPORTED` for one that is not a OneIP output.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_unroute_v2ip_unit(const mxr_remote_t *remote, mxr_uid_t sink);

/**
 * Routes a OneIP sink's video to the source bay with this user-assigned name.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `name` is a NUL-terminated string.
 */
mxr_result_t mxr_select_video_source_by_name(const mxr_remote_t *remote,
                                             mxr_bay_uid_t sink,
                                             const char *name);

/**
 * Routes a OneIP sink's audio to the source bay with this user-assigned name.
 *
 * `format` may be null to leave the sink's audio format alone.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `name` is a NUL-terminated string, and
 * `format` is null or points at an initialised [`mxr_audio_format_t`].
 */
mxr_result_t mxr_select_audio_source_by_name(const mxr_remote_t *remote,
                                             mxr_bay_uid_t sink,
                                             const char *name,
                                             const mxr_audio_format_t *format);

/**
 * Routes a OneIP sink's audio to a multicast group directly, for a source this
 * client has not heard advertise it.
 *
 * `audio_port` may be zero for the default, and `format` may be null to leave
 * the sink's audio format alone.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `audio_ip` is a NUL-terminated dotted
 * quad, and `format` is null or points at an initialised
 * [`mxr_audio_format_t`].
 */
mxr_result_t mxr_select_audio_source_addr(const mxr_remote_t *remote,
                                          mxr_bay_uid_t sink,
                                          const char *audio_ip,
                                          uint16_t audio_port,
                                          const mxr_audio_format_t *format);

/**
 * Sends the mesh's whole list of OneIP sources, as the mesh controller does.
 *
 * A unit named in the list, hearing it from the controller it follows,
 * registers every unit listed and unregisters every source unit that is not,
 * so the list must always be complete. A list longer than one frame goes out
 * in numbered pages. `count` zero sends the empty list.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a null `entries` with a non-zero `count`, an
 * address that is not IPv4, or more than 65535 entries.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`. `entries` is
 * null or points at `count` entries whose addresses are null or
 * NUL-terminated.
 */
mxr_result_t mxr_send_v2ip_source_list(const mxr_remote_t *remote,
                                       const mxr_v2ip_source_entry_t *entries,
                                       size_t count);

/**
 * Has OneIP output `sink` mirror output `mirrored`, or stop mirroring for a
 * zero `mirrored`.
 *
 * Every unit keeps it, and the output follows the one it mirrors.
 * `MXR_ERR_NOT_FOUND` for an output not heard from,
 * `MXR_ERR_UNSUPPORTED` for one that is not a OneIP output,
 * `MXR_ERR_NOT_REPORTED` before its bay is, and `MXR_ERR_INVALID_ARGUMENT`
 * for an output mirroring itself.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_mirroring(const mxr_remote_t *remote, mxr_uid_t sink, mxr_uid_t mirrored);

/**
 * Replaces the `count` sources at `filtered` that OneIP output `sink` may not
 * show. `count` zero clears the list.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a null `filtered` with a non-zero `count`,
 * or more than `MXR_V2IP_SOURCE_FILTER_MAX` sources; otherwise as
 * `mxr_set_v2ip_mirroring()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`. `filtered` is
 * null or points at `count` uids.
 */
mxr_result_t mxr_set_v2ip_source_filter(const mxr_remote_t *remote,
                                        mxr_uid_t sink,
                                        const mxr_uid_t *filtered,
                                        size_t count);

/**
 * Sets the window of a video wall OneIP output `tiling.target` shows.
 *
 * `MXR_ERR_NOT_FOUND` for an output not heard from and
 * `MXR_ERR_UNSUPPORTED` for one that is not a OneIP output.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_tiling(const mxr_remote_t *remote, mxr_tiling_config_t tiling);

/**
 * Changes OneIP unit `settings.target`'s remote control and CEC settings.
 *
 * The unit ignores `rc_status` and `status_name`, which are its own to
 * report. `ip` empty sends no address. `MXR_ERR_INVALID_ARGUMENT` for an
 * `ip` that is not IPv4, a field without its NUL, an `rc_status` above
 * `MXR_RC_STATUS_MAX` or a `status_name` longer than
 * `MXR_RC_STATUS_NAME_MAX`; `MXR_ERR_NOT_FOUND` for a unit not heard
 * from and `MXR_ERR_UNSUPPORTED` for one that is not a OneIP unit.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `settings`
 * is null or points at a readable [`mxr_rc_settings_t`].
 */
mxr_result_t mxr_set_rc_settings(const mxr_remote_t *remote, const mxr_rc_settings_t *settings);

/**
 * Marks the setup of every unit that hears it completed, or not.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_mesh_setup_completed(const mxr_remote_t *remote, bool completed);

/**
 * Confirms the VLAN configuration a OneIP device runs pending, as its mesh
 * controller does, echoing what the device last reported.
 *
 * `MXR_ERR_NOT_FOUND` for a device not heard from, `MXR_ERR_UNSUPPORTED` for
 * one without VLANs, `MXR_ERR_NOT_REPORTED` before it reports its
 * configuration, and `MXR_ERR_INVALID_ARGUMENT` while it has no change
 * pending.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_confirm_v2ip_vlan(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Sets the installer id of every unit that hears it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_mesh_installer(const mxr_remote_t *remote, uint16_t installer);

/**
 * Routes a OneIP sink's video, audio and ancillary streams to multicast groups
 * the caller names.
 *
 * This is the only way to reach a stream no device on the mesh advertises,
 * such as one the calling program is transmitting itself; the routes by
 * source port and by name can only name a stream some bay has announced.
 *
 * Set all three groups. The firmware decides whether a sink has a manual
 * route by looking at the video and ancillary groups, so a route that leaves
 * either unset does not register as one and the sink falls back to the audio
 * source its mesh picks.
 *
 * A null `format` sends 48kHz stereo rather than omitting the field. The
 * firmware stores whatever the frame carries and hands it to the FPGA
 * unexamined, so a frame without a format leaves a zero sample rate there,
 * which the FPGA rejects and which takes the switch down with it.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `route` points at an initialised
 * [`mxr_v2ip_route_t`] whose addresses are null or NUL-terminated strings,
 * and `format` is null or points at an initialised [`mxr_audio_format_t`].
 */
mxr_result_t mxr_select_source_addr(const mxr_remote_t *remote,
                                    mxr_bay_uid_t sink,
                                    const mxr_v2ip_route_t *route,
                                    const mxr_audio_format_t *format);

/**
 * Renames a bay. The device stores the first 16 bytes.
 *
 * An empty name asks the unit to reset the bay to its default name. The unit
 * picks that name and reports it in its next bay list, so the bay keeps its
 * current name here until then.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `name` is a NUL-terminated string.
 */
mxr_result_t mxr_set_bay_name(const mxr_remote_t *remote, mxr_bay_uid_t bay, const char *name);

/**
 * Hides a bay from the installation's user interface, or shows it again.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_bay_hidden(const mxr_remote_t *remote, mxr_bay_uid_t bay, bool hidden);

/**
 * Switches an input bay's EDID profile.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_select_edid_profile(const mxr_remote_t *remote,
                                     mxr_bay_uid_t bay,
                                     uint16_t profile);

/**
 * Sends a remote-control action to whatever is attached to a bay.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_send_action(const mxr_remote_t *remote, mxr_bay_uid_t bay, uint16_t action);

/**
 * Sends a remote-control key press to whatever is attached to a bay.
 *
 * The device forwards it over CEC, infrared or IP, whichever that bay is
 * configured for; the caller does not choose. `key` is one of the `MXR_KEY_*`
 * values, or a raw code above `MXR_KEY_CUSTOM_CEC` or `MXR_KEY_CUSTOM_SKY`.
 * A value this library has no name for is sent as it was given.
 *
 * A key for an output whose source is on another unit goes to that source,
 * which works on every firmware: a OneIP unit whose firmware does not pass a
 * key on to the unit sending its output's stream drops one sent to its
 * output. A key for an output showing an input of its own unit goes to the
 * output, which keys its display with the input's driver. With nothing
 * routed it is refused with `MXR_ERR_NOT_REPORTED`. A unit sends nothing back for a
 * key, so whether it arrived can only be seen on whatever it was for.
 *
 * `mxr_send_action()` names an outcome instead, and lets the device decide
 * which keys reach it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_send_key(const mxr_remote_t *remote, mxr_bay_uid_t bay, uint16_t key);

/**
 * Powers on what is attached to a bay.
 *
 * Once the frame is away, `mxr_bay_info_t.power_status` reads on, and goes
 * back to what the unit reports if it has not reported that within 20 seconds.
 * `mxr_bay_power_transition()` tells the two apart.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_power_on(const mxr_remote_t *remote, mxr_bay_uid_t bay);

/**
 * Powers off what is attached to a bay.
 * The power status follows as for `mxr_power_on()`.
 *
 * A unit can take a display that is shutting down for one that is on. A report
 * that it is on, within 30 seconds of the first that it is off, shows only when
 * the unit has not taken it back 15 seconds later.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_power_off(const mxr_remote_t *remote, mxr_bay_uid_t bay);

/**
 * Sets a bay's volume percentage, and its mute state when `muted` is not
 * `MXR_UNKNOWN`. With `MXR_UNKNOWN` the bay keeps the mute state it last
 * reported.
 *
 * For ten seconds after the command, a report that contradicts it is held
 * back: some amplifiers answer with the mute state from before it.
 *
 * A bay with no volume control of its own is set through its `linked_bay`,
 * so an output wired to an amplifier zone reaches that zone.
 *
 * A ProAmp8's Dolby group is set through its first zone. A command to another
 * output of the group, or to its subwoofer output, is refused as
 * `MXR_ERR_UNSUPPORTED`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_volume(const mxr_remote_t *remote,
                            mxr_bay_uid_t bay,
                            uint8_t volume,
                            mxr_tribool_t muted);

/**
 * Asks a bay to step its volume up.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_volume_up(const mxr_remote_t *remote, mxr_bay_uid_t bay);

/**
 * Asks a bay to step its volume down.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_volume_down(const mxr_remote_t *remote, mxr_bay_uid_t bay);

/**
 * Mutes or unmutes a bay, leaving its volume alone.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_muted(const mxr_remote_t *remote, mxr_bay_uid_t bay, bool muted);

/**
 * Writes an amplifier zone's gain, delay, tone and power settings.
 *
 * This replaces every setting at once, so a caller changing one reads the
 * current set with `mxr_bay_amp_settings()`
 * first.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `settings` points at an initialised
 * [`mxr_amp_zone_settings_t`].
 */
mxr_result_t mxr_set_amp_zone_settings(const mxr_remote_t *remote,
                                       mxr_bay_uid_t bay,
                                       const mxr_amp_zone_settings_t *settings);

/**
 * Sets a ProAmp8's Dolby mode, 0 standard, 1 three-zone or 2 four-zone,
 * and whether it up-mixes PCM to 5.1.
 *
 * Both are applied together, so a caller changing one reads the other with
 * `mxr_dolby_settings()` first. Refused with `MXR_ERR_INVALID_ARGUMENT` for
 * any other mode, and unless the device has reported its Dolby settings.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_set_amp_dolby_settings(const mxr_remote_t *remote,
                                        mxr_uid_t uid,
                                        uint8_t mode,
                                        bool pcm_upmix);

/**
 * Routes an output to an input of the same device; a `source` whose device
 * is zero routes nothing to it.
 *
 * Nothing answers: the bays keep their sources until the device reports its
 * routing. Refused for a OneIP unit, and unless `sink` is an output and
 * `source` an input of one device.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_set_route(const mxr_remote_t *remote, mxr_bay_uid_t sink, mxr_bay_uid_t source);

/**
 * Plays test tone `tone`, one of `MXR_AMP_TEST_TONE_*`, on an amplifier's
 * output for `seconds`, replacing any tone playing there.
 *
 * The amplifier unmutes a muted output for the tone and mutes it again
 * after. Refused with `MXR_ERR_INVALID_ARGUMENT` for another tone and for
 * `seconds` below 2; `mxr_stop_amp_test_tone()` stops a tone early. Refused
 * with `MXR_ERR_UNSUPPORTED` unless `bay` is one of output bays 0 to 7 of an
 * amplifier on protocol 0x39 or later. Nothing answers.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_play_amp_test_tone(const mxr_remote_t *remote,
                                    mxr_bay_uid_t bay,
                                    uint8_t tone,
                                    uint8_t seconds);

/**
 * Stops the test tone on an amplifier's output.
 *
 * As `mxr_play_amp_test_tone()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_stop_amp_test_tone(const mxr_remote_t *remote, mxr_bay_uid_t bay);

/**
 * Sets whether an amplifier restores its volumes on startup.
 *
 * `mxr_amp_volume_backup()` reads the new setting at once; the amplifier
 * reports its own within a second. Refused with `MXR_ERR_UNSUPPORTED` unless
 * the device is an amplifier on protocol 0x39 or later.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_set_amp_volume_backup(const mxr_remote_t *remote, mxr_uid_t uid, bool enabled);

/**
 * Mutes or unmutes one of a device's audio endpoints.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it. Refused with
 * `MXR_ERR_UNSUPPORTED` unless the endpoint reports the MUTE feature. Once
 * the frame is away, `mxr_audio_endpoint_status()` reads the new state until
 * the device reports its endpoints again.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_audio_endpoint_muted(const mxr_remote_t *remote,
                                          mxr_uid_t device,
                                          uint16_t endpoint,
                                          bool muted);

/**
 * Locks or unlocks an audio endpoint's source: while it is locked, a video
 * route change leaves the endpoint's audio source alone.
 *
 * `MXR_ERR_NOT_REPORTED` before the device has reported its audio endpoints,
 * and `MXR_ERR_UNSUPPORTED` for an endpoint without `MXR_AUDIO_AUDIO_LOCK`,
 * sending nothing in either case. Once the frame is away,
 * `mxr_audio_endpoint_status()` reads the new state until the device reports
 * its endpoints again.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_audio_endpoint_locked(const mxr_remote_t *remote,
                                           mxr_uid_t device,
                                           uint8_t endpoint,
                                           bool locked);

/**
 * Activates or clears an audio endpoint's trigger.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it. Refused with
 * `MXR_ERR_UNSUPPORTED` unless the endpoint reports the TRIGGER feature. Once
 * the frame is away, `mxr_audio_endpoint_status()` reads the new state until
 * the device reports its endpoints again.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_audio_endpoint_trigger(const mxr_remote_t *remote,
                                            mxr_uid_t device,
                                            uint16_t endpoint,
                                            bool active);

/**
 * Sets an audio endpoint's volume. Always `MXR_ERR_UNSUPPORTED`.
 *
 * No unit acts on this command: the audio module defines it but neither
 * sends nor handles it, and a unit on released firmware reads the same
 * sub-opcode as a request to select an output.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_audio_endpoint_volume(const mxr_remote_t *remote,
                                           mxr_uid_t device,
                                           uint16_t endpoint,
                                           uint32_t volume);

/**
 * Points one device's audio endpoint at another device's.
 *
 * `sink` is the end doing the listening and `source` the end being
 * listened to.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frames were
 * sent and not that anything acted on them.
 *
 * The route is the one every unit finds from the two devices' reported
 * endpoint tables, a OneIP stream joining one device to the other. Each device owning an
 * endpoint fed on the way is sent the whole request, from the sink's end;
 * `MXR_ERR_UNSUPPORTED`, sending nothing, when no route leads from the source
 * to the sink. A unit on released firmware up to 4.4.2 routes only between
 * its own endpoints: `MXR_ERR_UNSUPPORTED` for a route reaching it from
 * another unit.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_select_audio_endpoint_input(const mxr_remote_t *remote,
                                             mxr_uid_t sink,
                                             uint16_t sink_endpoint,
                                             mxr_uid_t source,
                                             uint16_t source_endpoint);

/**
 * Asks a device for an EDID: the one the display on its output publishes, or
 * the one the device presents to the source on its input.
 *
 * The device answers a moment later. The bytes reach `on_edid_received` and
 * stay readable through `mxr_device_edid()`.
 *
 * Only OneIP hardware handles this opcode. A matrix or an amplifier accepts
 * the frame and answers nothing, at any protocol version, so the silence that
 * follows is permanent rather than a reply still to come. `MXR_OK` here means
 * the frame was sent, and nothing more; a caller polling for an EDID should
 * ask a device that can answer rather than wait on one that cannot.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_edid(const mxr_remote_t *remote, mxr_uid_t device, bool output);

/**
 * Asks for a detailed signal report from every bay of one device, or - with
 * the zero uid - from every bay on the network.
 *
 * Devices report on their own when a signal changes, so this is what a client
 * that has just started needs: without it, a bay that has been showing the
 * same picture for an hour says nothing until it changes.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_signal_status(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Subscribes to, or unsubscribes from, a device's OneIP statistics.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_subscribe_v2ip_stats(const mxr_remote_t *remote, mxr_uid_t device, bool subscribe);

/**
 * Reboots a device.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_reboot(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Asks every unit to reboot: 0x28 with the single byte 0xFF, to both
 * endpoints, as a unit's own `/network/remote/reboot` sends it. A unit takes it only
 * from its mesh controller or a management application.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_reboot_all(const mxr_remote_t *remote);

/**
 * Asks every unit of the mesh to reboot: 0x28 with no payload, to both
 * endpoints, as a mesh controller's mesh reboot sends it. A unit takes it
 * only from its mesh controller or a management application.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_reboot_mesh(const mxr_remote_t *remote);

/**
 * Asks every unit to factory-reset and reboot: 0x3A with the single byte
 * 0xFF, to both endpoints, as a unit's own `/network/remote/factoryreset`
 * sends it. A unit takes it only from its mesh controller or a management
 * application.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_factory_reset_all(const mxr_remote_t *remote);

/**
 * Asks a device to announce itself now, so a device suspected to be gone is
 * confirmed or ruled out within a second or two.
 *
 * `MXR_ERR_PROTOCOL_TOO_OLD` for a device below protocol 0x2A, which does not
 * answer one.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_ping(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Hands a OneIP source's stream addresses back to automatic assignment,
 * undoing addresses that were set on it by hand. The device's next
 * configuration report carries the addresses it ends up with.
 *
 * `MXR_ERR_UNSUPPORTED` for a device that is not a OneIP source, and
 * `MXR_ERR_PROTOCOL_TOO_OLD` for one below protocol 0x2B, which ignores it,
 * sending nothing in either case.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_auto_assign_v2ip_source_addresses(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Sets the time zone of every device that hears it: `zone` an IANA name such
 * as `Europe/Amsterdam`, `rule` the POSIX TZ rule the devices keep time by.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for an empty string, or one of
 * `MXR_TIME_ZONE_NAME_LEN` or `MXR_TIME_ZONE_RULE_LEN` bytes or more. The
 * mesh controller takes it too and announces it from then on.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `zone` and `rule` are
 * NUL-terminated strings.
 */
mxr_result_t mxr_set_mesh_time_zone(const mxr_remote_t *remote, const char *zone, const char *rule);

/**
 * Clears the time zone of every device that hears it, which then keeps UTC:
 * `mxr_set_mesh_time_zone()` with an empty name and rule, which that call
 * refuses.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_clear_mesh_time_zone(const mxr_remote_t *remote);

/**
 * Sets the clock of every device that hears it to `utc`, in seconds since
 * 1970 UTC. A device keeps its own clock where that is within 2s.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a time past what 32 bits of seconds hold.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_mesh_time(const mxr_remote_t *remote, uint64_t utc);

/**
 * Sends a mesh operation to every device.
 *
 * A unit takes the operations that change a mesh from its controller or a
 * management application, which this client announces itself as. Nothing
 * acknowledges them: a unit that took one reports the mesh controller it
 * follows from then on, which `on_mesh_master_changed` carries.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a null operation.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `operation`
 * is null or points at an initialised struct.
 */
mxr_result_t mxr_send_mesh_operation(const mxr_remote_t *remote,
                                     const mxr_mesh_operation_t *operation);

/**
 * Asks every unit to detect its bays, as a mesh controller's detect does.
 * Current firmware takes the frame and does nothing with it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_send_v2ip_detect_bays(const mxr_remote_t *remote);

/**
 * Tells every unit to flash the latest video processor image it holds, as a
 * mesh controller's `/v2ip/upgrade/1` does. A unit flashes only when its
 * running image differs; `mxr_upgrade_unit_fpga()` forces one unit.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_upgrade_all_fpga(const mxr_remote_t *remote);

/**
 * Tells every unit to check its update server for new firmware now.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_send_monitoring_pulse(const mxr_remote_t *remote);

/**
 * Turns a OneIP sink's automatic scaling on or off.
 *
 * Automatic scaling and a configured output mode are separate reasons for a
 * sink to scale, and this moves only the first: a sink with a mode configured
 * goes on scaling to it with automatic scaling off. Turning both off is this
 * call plus `mxr_clear_v2ip_output_mode()`.
 *
 * Nothing acknowledges the frame, so `MXR_OK` means it was sent. Read the sink
 * back with `mxr_v2ip_details()`, and trust the scaling fields only where the
 * device reports `MXR_FEATURE_CONFIG_INITIALISED`.
 *
 * **Read any route you still need before writing.** The sink rebuilds and
 * rebroadcasts its subscription in response, and the addresses in
 * `mxr_v2ip_details()` can read as zero for up to a minute afterwards.
 *
 * `MXR_ERR_UNSUPPORTED` for a unit below protocol 0x2F: released firmware
 * drops a scaling write from management.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_auto_scaling(const mxr_remote_t *remote, mxr_uid_t device, bool enabled);

/**
 * Has a OneIP sink skip its check that the display lists 4:2:0, or check
 * again. The write restates the sink's match-source setting as it last
 * reported it, as one bit marks both valid. Otherwise as
 * `mxr_set_v2ip_auto_scaling()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_skip_420(const mxr_remote_t *remote, mxr_uid_t device, bool enabled);

/**
 * Marks the video, audio and ancillary streams a OneIP source sends with
 * these DSCP values, all three at once.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a value above 63 and `MXR_ERR_UNSUPPORTED`
 * for a device that does not announce a source, sending nothing in either
 * case. Nothing acknowledges the frame; `mxr_v2ip_details()` reads the
 * marking written until the device reports its own.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_dscp(const mxr_remote_t *remote,
                               mxr_uid_t device,
                               uint8_t video,
                               uint8_t audio,
                               uint8_t anc);

/**
 * Switches on/off settings of a OneIP device, all to the same value.
 *
 * `setting` is one or more `MXR_V2IP_SETTING_*` on/off bits, each one the
 * device has reported. Returns `MXR_ERR_NOT_REPORTED` before the device has
 * reported its settings, `MXR_ERR_UNSUPPORTED` for a setting it does not have
 * and `MXR_ERR_INVALID_ARGUMENT` for a bit that is not an on/off setting,
 * sending nothing in each case: the device ignores such a write. Until the
 * device reports back, `mxr_v2ip_device_settings()` reads what was written.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_device_setting(const mxr_remote_t *remote,
                                         mxr_uid_t device,
                                         uint32_t setting,
                                         bool enabled);

/**
 * Sets the infrared profile of a OneIP device's global infrared port.
 *
 * `profile` is from 0 up to, not including, `MXR_V2IP_IR_PROFILE_MAX`.
 * Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_ir_profile(const mxr_remote_t *remote, mxr_uid_t device, int8_t profile);

/**
 * Sets how many idle minutes a OneIP device waits before it powers down by
 * itself, 0 for never. Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_auto_power_save(const mxr_remote_t *remote,
                                          mxr_uid_t device,
                                          uint16_t minutes);

/**
 * Sets a OneIP device's daily power save windows from `schedule`'s `start`
 * and `end`; its `auto_minutes` is not sent.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a time not below
 * `MXR_V2IP_MINUTES_PER_DAY`. Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `schedule`
 * is null or points at an initialised `mxr_v2ip_power_save_t`.
 */
mxr_result_t mxr_set_v2ip_power_save_schedule(const mxr_remote_t *remote,
                                              mxr_uid_t device,
                                              const mxr_v2ip_power_save_t *schedule);

/**
 * Changes settings on every OneIP device of the mesh with one frame.
 *
 * `settings` carries the settings behind their `MXR_V2IP_SETTING_*` bits in
 * `valid`, as `mxr_v2ip_device_settings()` reports them; its `ir_profiles`
 * is not sent. `power_save` carries the idle minutes and the schedule, and
 * may be null when `valid` has neither. Each device applies the settings it
 * has and ignores the rest.
 *
 * `MXR_ERR_INVALID_ARGUMENT`, sending nothing, when no setting is carried,
 * when one only a device reports is, for a PTP setting, which
 * `mxr_set_all_v2ip_ptp_settings()` carries, for the power save level, which
 * `mxr_set_all_v2ip_power_save_level()` carries, for a PTP message, SAP
 * timing, stream TTL or rotation setting, which
 * `mxr_set_all_v2ip_ptp_messages()` carries, for a profile out of range or a schedule time not below
 * `MXR_V2IP_MINUTES_PER_DAY`. Nothing is cached: a device that applies a
 * change reports it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, `settings` is
 * null or points at an initialised `mxr_v2ip_device_settings_t`, and
 * `power_save` is null or points at an initialised `mxr_v2ip_power_save_t`.
 */
mxr_result_t mxr_set_all_v2ip_device_settings(const mxr_remote_t *remote,
                                              const mxr_v2ip_device_settings_t *settings,
                                              const mxr_v2ip_power_save_t *power_save);

/**
 * Switches a OneIP device's power save on, so it powers down by itself to the
 * level it picks, or off, so it powers down only when asked. On is written as
 * a mesh controller writes it, with `MXR_V2IP_SETTING_POWER_SAVE_DISABLED`
 * clear and `MXR_V2IP_SETTING_POWER_SAVE_LEVEL` at 0. Otherwise as
 * `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_power_save(const mxr_remote_t *remote, mxr_uid_t device, bool enabled);

/**
 * Switches power save on or off on every OneIP device of the mesh with one
 * frame, as `mxr_set_v2ip_power_save()` writes it. Otherwise as
 * `mxr_set_all_v2ip_device_settings()`, which carries the other settings.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_all_v2ip_power_save(const mxr_remote_t *remote, bool enabled);

/**
 * Writes the level a OneIP device powers down to in power save,
 * `MXR_V2IP_POWER_SAVE_LEVEL_*`, which switches power save on. A device picks
 * its level itself and ignores the one written, except one whose firmware
 * predates picking it, which takes the level as its setting;
 * `mxr_unit_power_save()` says which levels that unit offers. The level is
 * not cached: `mxr_v2ip_power_save_level()` reads what the device reports.
 * `MXR_ERR_INVALID_ARGUMENT` for a level with no name. Otherwise as
 * `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_power_save_level(const mxr_remote_t *remote,
                                           mxr_uid_t device,
                                           uint8_t level);

/**
 * Writes the power save level of every OneIP device of the mesh with one
 * frame, `MXR_V2IP_POWER_SAVE_LEVEL_*`, which switches power save on. Each
 * device takes the level as `mxr_set_v2ip_power_save_level()` describes.
 * `MXR_ERR_INVALID_ARGUMENT`, sending nothing, for a level with no name.
 * Otherwise as
 * `mxr_set_all_v2ip_device_settings()`,
 * which carries the other settings.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_all_v2ip_power_save_level(const mxr_remote_t *remote, uint8_t level);

/**
 * Sets how a OneIP device paces its PTP messages, its SAP timings, its
 * streams' TTL and its output's rotation: the values of `messages` behind
 * the `MXR_V2IP_SETTING_PTP_*` message bits, `MXR_V2IP_SETTING_SAP_EXPIRE`
 * and `_SAP_INTERVAL`, `MXR_V2IP_SETTING_STREAM_TTL` and
 * `MXR_V2IP_SETTING_SINK_ROTATION` in `valid`. `MXR_ERR_INVALID_ARGUMENT`,
 * sending nothing, for a null `messages`, for no such bit or any other bit in
 * `valid`, for a DSCP above 63, for a stream TTL of 0, or for a rotation that
 * is not 0 or a multiple of the `sink_rotation_step` the device reports.
 * Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `messages`
 * is null or points at an initialised `mxr_v2ip_ptp_messages_t`.
 */
mxr_result_t mxr_set_v2ip_ptp_messages(const mxr_remote_t *remote,
                                       mxr_uid_t device,
                                       uint32_t valid,
                                       const mxr_v2ip_ptp_messages_t *messages);

/**
 * Sets how a OneIP device's output mixes 5.1 and 7.1 PCM down to stereo: the
 * `mode`, `level` and `lfe` of `downmix`, which the device applies together;
 * `state` and `channels` are ignored. `MXR_ERR_INVALID_ARGUMENT`, sending
 * nothing, for a null `downmix` or a mode, level or LFE percent out of range,
 * and `MXR_ERR_UNSUPPORTED` for a device that reports no downmix, as
 * `mxr_v2ip_downmix()` reads it. Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `downmix`
 * is null or points at an initialised `mxr_v2ip_downmix_t`.
 */
mxr_result_t mxr_set_v2ip_downmix(const mxr_remote_t *remote,
                                  mxr_uid_t device,
                                  const mxr_v2ip_downmix_t *downmix);

/**
 * Sets the locale a OneIP device runs, by its name as the device's
 * `/system/locale` names it, such as `NL_NL`. Sent also to a device that
 * hasn't reported its settings yet, as one takes a locale it knows.
 * `MXR_ERR_INVALID_ARGUMENT`, sending nothing, for a name that is null,
 * empty, longer than `MXR_V2IP_LOCALE_LEN - 1` bytes or not printable ASCII,
 * and `MXR_ERR_UNSUPPORTED` for a device whose settings arrived without a
 * locale. Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `locale` is
 * null or a NUL-terminated string.
 */
mxr_result_t mxr_set_v2ip_locale(const mxr_remote_t *remote, mxr_uid_t device, const char *locale);

/**
 * Changes how every OneIP device of the mesh paces its PTP messages, with one
 * frame. As `mxr_set_v2ip_ptp_messages()` for its arguments, except that a
 * rotation is refused only above `MXR_V2IP_SINK_ROTATION_MAX`, and each
 * device takes it only by its own step. Otherwise as
 * `mxr_set_all_v2ip_device_settings()`, which carries the other settings.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `messages`
 * is null or points at an initialised `mxr_v2ip_ptp_messages_t`.
 */
mxr_result_t mxr_set_all_v2ip_ptp_messages(const mxr_remote_t *remote,
                                           uint32_t valid,
                                           const mxr_v2ip_ptp_messages_t *messages);

/**
 * Sets the PTP mode a OneIP device runs, `MXR_V2IP_PTP_MODE_*`.
 * `MXR_ERR_INVALID_ARGUMENT` for a mode with no name. Otherwise as
 * `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_ptp_mode(const mxr_remote_t *remote, mxr_uid_t device, uint8_t mode);

/**
 * Sets the PTP domain a OneIP device runs in. `MXR_ERR_INVALID_ARGUMENT` above
 * `MXR_V2IP_PTP_DOMAIN_MAX`. Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_ptp_domain(const mxr_remote_t *remote, mxr_uid_t device, uint8_t domain);

/**
 * Sets the priority1 a OneIP device announces as a PTP grandmaster, lower
 * winning. Otherwise as `mxr_set_v2ip_device_setting()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_ptp_priority1(const mxr_remote_t *remote,
                                        mxr_uid_t device,
                                        uint8_t priority1);

/**
 * Changes PTP settings on every OneIP device of the mesh with one frame.
 *
 * `valid` names the `MXR_V2IP_SETTING_PTP_*` bits to send, and `ptp` carries
 * their values. `MXR_ERR_INVALID_ARGUMENT`, sending nothing, for a null `ptp`,
 * for no PTP bit or any other bit in `valid`, or for a mode or domain out of
 * range. Otherwise as `mxr_set_all_v2ip_device_settings()`, which carries the
 * other settings.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `ptp` is
 * null or points at an initialised `mxr_v2ip_ptp_settings_t`.
 */
mxr_result_t mxr_set_all_v2ip_ptp_settings(const mxr_remote_t *remote,
                                           uint32_t valid,
                                           const mxr_v2ip_ptp_settings_t *ptp);

/**
 * Has a OneIP output play the stream a session description describes.
 *
 * The description goes out in pages of up to 1 KB, and the output plays it
 * once the last page is in. It takes them only from its mesh controller or a
 * management application, which this client announces itself as. Nothing
 * acknowledges the pages: `mxr_v2ip_sink_sdp()` reads what the output
 * reports next. `MXR_ERR_INVALID_ARGUMENT` for a null or empty description or
 * one longer than `MXR_V2IP_SDP_MAX` bytes, `MXR_ERR_UNSUPPORTED` for a device
 * that is not a OneIP output and `MXR_ERR_PROTOCOL_TOO_OLD` for one below
 * protocol 0x2E, sending nothing in each case.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `sdp` is
 * null or a NUL-terminated string.
 */
mxr_result_t mxr_play_v2ip_sdp(const mxr_remote_t *remote, mxr_uid_t device, const char *sdp);

/**
 * Stops the stream a OneIP output plays from a session description. As
 * `mxr_play_v2ip_sdp()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_stop_v2ip_sdp(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Sets what a OneIP output shows while it plays audio alone. As
 * `mxr_play_v2ip_sdp()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_sdp_screen(const mxr_remote_t *remote, mxr_uid_t device, uint8_t screen);

/**
 * Asks a OneIP output what it plays from a session description now. As
 * `mxr_play_v2ip_sdp()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_v2ip_sink_sdp(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Asks a OneIP output what it plays from a session description and for the
 * description itself, which `mxr_v2ip_sink_description()` then reads.
 * `MXR_ERR_PROTOCOL_TOO_OLD` below protocol 0x31, where an output ignores
 * the ask for the description. Otherwise as `mxr_play_v2ip_sdp()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_v2ip_sink_description(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Asks a OneIP source unit how its streams are encrypted now, rather than at
 * its next report; `mxr_v2ip_privacy()` reads the answer.
 * `MXR_ERR_UNSUPPORTED` for a device that is not a OneIP source, and
 * `MXR_ERR_PROTOCOL_TOO_OLD` for one below protocol 0x30.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_v2ip_privacy(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Asks every OneIP source unit of the mesh how its streams are encrypted, as
 * `mxr_request_v2ip_privacy()` asks one. A unit below protocol 0x30 ignores
 * it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_all_v2ip_privacy(const mxr_remote_t *remote);

/**
 * Asks a unit for the message on its output; `mxr_osd_message()` reads the
 * answer. `MXR_ERR_UNSUPPORTED` for a device that is not a OneIP output.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_osd_message(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Shows a message on a unit's output, in place of any it has, until the unit
 * restarts.
 *
 * `logo` is shown with it: 0 the built-in logo, -1 none, 1 to 5 a logo slot.
 * `priority` is `MXR_OSD_MESSAGE_PRIORITY_*`. `text` is markup of at most
 * `MXR_OSD_MESSAGE_TEXT_MAX` bytes with no control character; empty, the
 * logo shows alone. The unit answers with the message it then has, which
 * `mxr_osd_message()` reads, `MXR_OSD_MESSAGE_REFUSED` set when its video
 * processor has no message layer.
 *
 * `MXR_ERR_INVALID_ARGUMENT`, sending nothing, for a null `text` and for a
 * logo, priority or text the unit would refuse, and `MXR_ERR_UNSUPPORTED`
 * for a device that is not a OneIP output.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `text` is
 * null or a NUL-terminated string.
 */
mxr_result_t mxr_show_osd_message(const mxr_remote_t *remote,
                                  mxr_uid_t device,
                                  int8_t logo,
                                  uint8_t priority,
                                  const char *text);

/**
 * Takes the message down from a unit's output. As `mxr_show_osd_message()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_clear_osd_message(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Clears a unit's current system status. As `mxr_upgrade_unit_fpga()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_clear_unit_status(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Upgrades a unit's video processor to the latest image it holds, or
 * flashes that image again when `force` is set and it already runs it.
 *
 * The unit takes a command only from its mesh controller or a management
 * application, which this client announces itself as. Nothing acknowledges
 * it: `mxr_unit_status()` reads what the unit reports next.
 * `MXR_ERR_UNSUPPORTED` for a device that is not a OneIP unit, and
 * `MXR_ERR_PROTOCOL_TOO_OLD` for one below protocol 0x2C.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_upgrade_unit_fpga(const mxr_remote_t *remote, mxr_uid_t device, bool force);

/**
 * Locates a unit: its board-ID LED flashes, and an output shows "Locate
 * Device" on its display. For 30 s when `timed` is set, until
 * `mxr_stop_locating_unit()` otherwise.
 *
 * `MXR_ERR_NOT_REPORTED` until the unit has reported its status, and
 * `MXR_ERR_UNSUPPORTED` for one whose report lacks
 * `MXR_UNIT_LOCATE_SUPPORTED`. The cached status takes `MXR_UNIT_LOCATE` at
 * once; the unit reports its own within 2 s, and again when a timed locate
 * ends. Otherwise as `mxr_upgrade_unit_fpga()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_locate_unit(const mxr_remote_t *remote, mxr_uid_t device, bool timed);

/**
 * Stops locating a unit. As `mxr_locate_unit()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_stop_locating_unit(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Switches a unit to an IP configuration from DHCP. As
 * `mxr_set_unit_network()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_unit_dhcp(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Gives a unit a static IP configuration, each address a dotted quad.
 *
 * `ip` and `netmask` are required; a null or empty gateway or DNS server is
 * sent as 0.0.0.0. `MXR_ERR_INVALID_ARGUMENT`, sending nothing, for text
 * that is not an address, an address a unit cannot hold, or a netmask that
 * is not a run of ones from the top.
 *
 * The unit applies the change at once and reverts it unless its mesh
 * controller confirms it in time; `mxr_unit_status()` reports
 * `MXR_UNIT_NET_PENDING` meanwhile, and `mxr_confirm_unit_network()`
 * confirms it. Otherwise as `mxr_upgrade_unit_fpga()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and each address
 * is null or a NUL-terminated string.
 */
mxr_result_t mxr_set_unit_network(const mxr_remote_t *remote,
                                  mxr_uid_t device,
                                  const char *ip,
                                  const char *netmask,
                                  const char *gateway,
                                  const char *dns1,
                                  const char *dns2);

/**
 * Keeps a unit's pending IP configuration, as its mesh controller does when
 * it hears the unit at its new address. As `mxr_upgrade_unit_fpga()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_confirm_unit_network(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Changes a OneIP device's VLAN configuration.
 *
 * Sends `vlan`'s ids, its `uplink` and its `MXR_V2IP_VLAN_TRUNK` bit; its
 * other flags, `active_uplink` and `revert_s` are the device's to report and
 * are not sent. Returns `MXR_ERR_INVALID_ARGUMENT` for an id above
 * `MXR_V2IP_VLAN_ID_MAX` or an uplink above `MXR_V2IP_VLAN_PORTS`,
 * `MXR_ERR_UNSUPPORTED` for a device without `MXR_FEATURE_VLAN` or an SFP
 * uplink on a device without `MXR_V2IP_VLAN_HAS_SFP`, and
 * `MXR_ERR_NOT_REPORTED` before the device has reported its configuration,
 * sending nothing in each case.
 *
 * The device reverts the change unless the mesh controller confirms it.
 * Nothing is cached: `mxr_v2ip_vlan()` reads what the device reports.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `vlan` is
 * null or points at an initialised `mxr_v2ip_vlan_t`.
 */
mxr_result_t mxr_set_v2ip_vlan(const mxr_remote_t *remote,
                               mxr_uid_t device,
                               const mxr_v2ip_vlan_t *vlan);

/**
 * Asks a OneIP sink for its test card, which it reports straight back;
 * `mxr_v2ip_testcard()` reads it.
 *
 * `MXR_ERR_NOT_REPORTED` before the sink has reported its video processor
 * features, `MXR_ERR_UNSUPPORTED` when they lack bit 0 of
 * `mxr_v2ip_features()` (the RTOS image), and `MXR_ERR_PROTOCOL_TOO_OLD` for
 * a sink below protocol 0x2B, sending nothing in each case. A sink with it
 * but without the module that draws the test card does not answer.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_v2ip_testcard(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Shows `MXR_V2IP_TEST_PATTERN_*` on a OneIP sink's output; `colour` is
 * `0xRRGGBB`, used by a flat pattern. The pattern runs until it is turned
 * off, and holds the output on while it does.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a pattern above
 * `MXR_V2IP_TEST_PATTERN_CARD` or a colour above `0xFFFFFF`. Otherwise as
 * `mxr_request_v2ip_testcard()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_test_pattern(const mxr_remote_t *remote,
                                       mxr_uid_t device,
                                       uint8_t pattern,
                                       uint32_t colour);

/**
 * Plays a test tone on a OneIP sink's output.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a value out of the ranges
 * `mxr_v2ip_test_tone_t` gives, unless its mode is `MXR_V2IP_TONE_MODE_OFF`,
 * which stops the tone whatever the rest holds. Otherwise as
 * `mxr_request_v2ip_testcard()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `tone` is
 * null or points at an initialised `mxr_v2ip_test_tone_t`.
 */
mxr_result_t mxr_set_v2ip_test_tone(const mxr_remote_t *remote,
                                    mxr_uid_t device,
                                    const mxr_v2ip_test_tone_t *tone);

/**
 * Sets a OneIP sink's lip-sync flash.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a value out of the ranges
 * `mxr_v2ip_test_sync_t` gives. Otherwise as `mxr_request_v2ip_testcard()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `sync` is
 * null or points at an initialised `mxr_v2ip_test_sync_t`.
 */
mxr_result_t mxr_set_v2ip_test_sync(const mxr_remote_t *remote,
                                    mxr_uid_t device,
                                    const mxr_v2ip_test_sync_t *sync);

/**
 * Sets the infrared profile of a OneIP device's output infrared port.
 *
 * `MXR_V2IP_IR_PROFILE_NOT_SET` makes the port follow the global one.
 * Otherwise as `mxr_set_v2ip_ir_profile()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_v2ip_sink_ir_profile(const mxr_remote_t *remote,
                                          mxr_uid_t device,
                                          int8_t profile);

/**
 * Sets the output format a OneIP sink scales to.
 *
 * The mode is checked here and `MXR_ERR_INVALID_ARGUMENT` returned without
 * sending anything, because a sink refuses a bad one in silence. Passing is
 * not a guarantee: the sink also weighs the format against the attached
 * display's EDID and against what its own output stage can produce.
 *
 * **Turn automatic scaling off first if it is on.** A sink silently refuses a
 * mode the display does not list while it is scaling automatically. Set the
 * mode, then turn automatic scaling back on if it was on.
 *
 * **Pass an `svd` and a `refresh` that agree.** A sink stores both halves and,
 * with its match-source setting on as it ships, reports back the SVD matching
 * the refresh it holds: a 60Hz SVD written with a refresh of 50 reads back as
 * that SVD's 50Hz sibling, once, and stays there. A sink with match-source off
 * reports the SVD it was given. Either way a pair that agrees reads back
 * unchanged and the format driven is the same, and the substitution appears on
 * the sink's next report rather than in the next `mxr_v2ip_details()`.
 *
 * A mode read from the sink's own web interface is not interchangeable with
 * this pair. That interface reports the SVD's 60Hz sibling and carries the
 * refresh in a field of its own, so writing back what it shows as the mode, on
 * its own, changes the setting rather than restoring it.
 *
 * **Read any route you still need before writing.** The sink rebuilds and
 * rebroadcasts its subscription in response, and the addresses in
 * `mxr_v2ip_details()` can read as zero for up to a minute afterwards.
 *
 * `MXR_ERR_UNSUPPORTED` for a unit below protocol 0x2F: released firmware
 * drops a scaling write from management.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `mode` points at an initialised
 * [`mxr_v2ip_output_mode_t`].
 */
mxr_result_t mxr_set_v2ip_output_mode(const mxr_remote_t *remote,
                                      mxr_uid_t device,
                                      const mxr_v2ip_output_mode_t *mode);

/**
 * Clears the output format a OneIP sink is configured to scale to.
 *
 * The sink stops scaling for that reason and keeps its automatic scaling
 * setting. This is the only way to express "no mode configured", and it is
 * what restoring a sink that had none requires: a sink reports no mode by
 * leaving `MXR_SCALING_FLAG_MODE_VALID` clear, which a write cannot say.
 *
 * **Read any route you still need before writing.** The sink rebuilds and
 * rebroadcasts its subscription in response, and the addresses in
 * `mxr_v2ip_details()` can read as zero for up to a minute afterwards.
 *
 * `MXR_ERR_UNSUPPORTED` for a unit below protocol 0x2F: released firmware
 * drops a scaling write from management.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_clear_v2ip_output_mode(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Shows a window on a sink's video wall without storing it.
 *
 * The window lasts until the sink is told otherwise or restarts;
 * `mxr_revert_video_wall()` puts back whatever it has stored. A zero width or
 * height shows the whole frame again.
 *
 * The geometry is checked here and `MXR_ERR_INVALID_ARGUMENT` returned
 * without sending anything, because the sink is not guaranteed to check it
 * itself.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it: `MXR_ERR_UNSUPPORTED` for a unit that does not report
 * `MXR_FEATURE_VIDEO_WALL`. Nothing answers, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `window` points at an initialised
 * [`mxr_video_wall_window_t`].
 */
mxr_result_t mxr_preview_video_wall(const mxr_remote_t *remote,
                                    mxr_uid_t sink,
                                    const mxr_video_wall_window_t *window);

/**
 * Stores a window as a sink's video wall.
 *
 * The geometry is checked here and `MXR_ERR_INVALID_ARGUMENT` returned
 * without sending anything. That matters more than a refused frame would: a
 * sink running a video-wall module older than 2026083100 writes the window to
 * its configuration before asking its video processor to apply it, and the
 * processor's refusal does not undo the write, so an out-of-spec window
 * survives a reboot and is re-offered on every stream restart until something
 * else replaces it. A power cycle does not clear it.
 *
 * A zero width or height stores "show the whole frame".
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it: `MXR_ERR_UNSUPPORTED` for a unit that does not report
 * `MXR_FEATURE_VIDEO_WALL`. Nothing answers, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `window` points at an initialised
 * [`mxr_video_wall_window_t`].
 */
mxr_result_t mxr_store_video_wall(const mxr_remote_t *remote,
                                  mxr_uid_t sink,
                                  const mxr_video_wall_window_t *window);

/**
 * Restores the window a sink has stored, discarding a preview.
 *
 * Carries no window: the sink already holds the one this puts back.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it: `MXR_ERR_UNSUPPORTED` for a unit that does not report
 * `MXR_FEATURE_VIDEO_WALL`. Nothing answers, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_revert_video_wall(const mxr_remote_t *remote, mxr_uid_t sink);

/**
 * Switches a multiviewer's window layout.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_view_mode(const mxr_remote_t *remote,
                                           mxr_uid_t device,
                                           uint8_t mode);

/**
 * Puts a source in one of a multiviewer's windows.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_video_source(const mxr_remote_t *remote,
                                              mxr_uid_t device,
                                              uint8_t screen,
                                              uint8_t source);

/**
 * Chooses which window a multiviewer takes its audio from.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_audio_source(const mxr_remote_t *remote,
                                              mxr_uid_t device,
                                              uint8_t source);

/**
 * Sets a multiviewer's output volume and mute state.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_audio_volume(const mxr_remote_t *remote,
                                              mxr_uid_t device,
                                              uint8_t volume,
                                              bool muted);

/**
 * Switches the EDID a multiviewer presents to its sources.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_edid_template(const mxr_remote_t *remote,
                                               mxr_uid_t device,
                                               uint8_t template_);

/**
 * Chooses which window a multiviewer forwards remote control to.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_remote_control(const mxr_remote_t *remote,
                                                mxr_uid_t device,
                                                uint8_t source);

/**
 * Sets the size of a multiviewer's picture-in-picture window.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_pip_size(const mxr_remote_t *remote,
                                          mxr_uid_t device,
                                          uint8_t size);

/**
 * Sets which corner a multiviewer's picture-in-picture window sits in.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_pip_position(const mxr_remote_t *remote,
                                              mxr_uid_t device,
                                              uint8_t position);

/**
 * Sets how a multiviewer fits a source into its window.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_aspect_ratio(const mxr_remote_t *remote,
                                              mxr_uid_t device,
                                              uint8_t aspect);

/**
 * Turns a multiviewer's automatic source switching on or off.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_auto_switch(const mxr_remote_t *remote,
                                             mxr_uid_t device,
                                             bool enable);

/**
 * Switches a multiviewer's output resolution.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_output_mode(const mxr_remote_t *remote,
                                             mxr_uid_t device,
                                             uint8_t mode);

/**
 * Sets a multiviewer's IT content flag.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_output_itc(const mxr_remote_t *remote,
                                            mxr_uid_t device,
                                            uint8_t mode);

/**
 * Switches a multiviewer's HDCP mode.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_hdcp_mode(const mxr_remote_t *remote,
                                           mxr_uid_t device,
                                           uint8_t mode);

/**
 * Maps one of a multiviewer's inputs to a source device.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_multiviewer_input_source(const mxr_remote_t *remote,
                                              mxr_uid_t device,
                                              uint8_t input,
                                              mxr_uid_t source);

/**
 * Asks a multiviewer to map its inputs to the sources it can see.
 *
 * A loadable module serves this, not the device firmware, and a model may
 * not have it. Nothing answers either way, so `MXR_OK` means the frame was
 * sent and not that anything acted on it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_multiviewer_auto_route(const mxr_remote_t *remote, mxr_uid_t device);

/**
 * Has every unit copy the given overlay settings and logo images, and keeps
 * them in place, writing the sync's number to `seq` when it is not null.
 *
 * `what` is `MXR_OSD_SYNC_WHAT_*` bits; `MXR_OSD_SYNC_WHAT_LOGO_SLOTS`
 * follows from `images`, which is null to leave every unit's own or
 * `MXR_OSD_SYNC_SLOTS` images. The library keeps its own copies.
 *
 * Units take it from the mesh controller or a management application,
 * which this client announces itself as. Each unit fetches the images from
 * an HTTP server this client runs on `mxr_config_t::logo_port`, then asks
 * for the settings, which this client answers until the sync is replaced or
 * `mxr_clear_osd_sync()`. Meanwhile it announces itself as the mesh's
 * overlay sync manager, so a unit waking from power save takes this sync
 * too, rather than the controller's. The controller can still send its own
 * over it. `mxr_osd_sync_report()` on each unit says how it went.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a sync copying nothing, more than 128
 * settings, a caption font over 31 or text over 360 bytes, a logo other than
 * -1 to 4, or an image that is not a PNG of at most 512 KB and 1920 by 1080
 * pixels, shown at over 100 percent; the sync held before stays. A sync
 * that fails to go out leaves none held.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`. `entries` is
 * null or points at `count` entries whose strings are null or
 * NUL-terminated. `images` is null or points at `MXR_OSD_SYNC_SLOTS` images,
 * each `png` null or pointing at `len` bytes. `seq` is null or writable.
 */
mxr_result_t mxr_send_osd_sync(const mxr_remote_t *remote,
                               uint8_t what,
                               const mxr_osd_sync_entry_t *entries,
                               size_t count,
                               const mxr_osd_sync_image_t *images,
                               uint16_t *seq);

/**
 * Keeps an overlay sync in place as `mxr_send_osd_sync()` does, serving its
 * images and answering units' requests for its settings, without having any
 * unit copy it now: a mesh controller holding the sync its units already took
 * from another source, to send a unit that joins with `mxr_resend_osd_sync()`.
 * Refused as `mxr_send_osd_sync()` is.
 *
 * # Safety
 *
 * As `mxr_send_osd_sync()`, without `seq`.
 */
mxr_result_t mxr_keep_osd_sync(const mxr_remote_t *remote,
                               uint8_t what,
                               const mxr_osd_sync_entry_t *entries,
                               size_t count,
                               const mxr_osd_sync_image_t *images);

/**
 * Has one unit copy the overlay sync this client holds again, writing the
 * new sync's number to `seq` when it is not null. As `mxr_send_osd_sync()`.
 *
 * `MXR_ERR_INVALID_ARGUMENT` while no sync is held.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `seq` is
 * null or writable.
 */
mxr_result_t mxr_resend_osd_sync(const mxr_remote_t *remote, mxr_uid_t device, uint16_t *seq);

/**
 * Has one unit show the given overlay settings and logo images in a
 * preview, without storing them, writing the preview sync's number to `seq`
 * when it is not null. The content is given as to `mxr_send_osd_sync()`.
 *
 * The unit takes it as it takes `mxr_send_osd_sync()`: it fetches the
 * images, from an HTTP server of the preview's own on a free port, and asks
 * for the settings, which this client answers from this content. The sync
 * held for the mesh, and what other units fetch, stay as they are. The unit
 * shows overlay `layer` in place of video from the start, 0 leaving its
 * output alone, and once it has every setting it reports
 * `MXR_OSD_SYNC_STATE_PREVIEWING` in `mxr_osd_sync_report()`. It reverts on
 * its own after `timeout_s` seconds, 0 standing for 300, unless
 * `mxr_hold_osd_preview()` restarts that. `mxr_commit_osd_preview()` stores
 * the settings and `mxr_revert_osd_preview()` puts the stored ones back. A
 * logo is stored as it is uploaded, so a revert does not take it back.
 *
 * A unit whose overlay module predates previews drops the sync and answers
 * nothing: a `MXR_OSD_SYNC_STATE_TAKING` report is the sign the unit
 * previews. One whose video processor is off reports
 * `MXR_OSD_SYNC_STATE_FAILED` rather than deferring, as does one that cannot
 * compose `layer`.
 *
 * The unit's preview is answered until it reports it stored, failed or put
 * back, or until this client commits, reverts or replaces it.
 *
 * `MXR_ERR_INVALID_ARGUMENT` as for `mxr_send_osd_sync()`, and for a timeout
 * over `MXR_OSD_PREVIEW_TIMEOUT_MAX`; `MXR_ERR_NOT_FOUND` for a unit not
 * heard; `MXR_ERR_UNSUPPORTED` for one that takes no overlay sync. Content
 * that fails to go out leaves no preview.
 *
 * # Safety
 *
 * As `mxr_send_osd_sync()`.
 */
mxr_result_t mxr_send_osd_preview(const mxr_remote_t *remote,
                                  mxr_uid_t device,
                                  uint8_t what,
                                  const mxr_osd_sync_entry_t *entries,
                                  size_t count,
                                  const mxr_osd_sync_image_t *images,
                                  uint8_t layer,
                                  uint16_t timeout_s,
                                  uint16_t *seq);

/**
 * Has a unit previewing sync `seq` show overlay `layer`, 0 leaving its
 * output alone, and restarts its timeout at `timeout_s` seconds from now, 0
 * standing for 300. A unit still taking the sync does so once it holds the
 * preview. Its next report, previewing again, answers it.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a timeout over
 * `MXR_OSD_PREVIEW_TIMEOUT_MAX`, and as `mxr_send_osd_preview()` for the
 * unit.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_hold_osd_preview(const mxr_remote_t *remote,
                                  mxr_uid_t device,
                                  uint16_t seq,
                                  uint8_t layer,
                                  uint16_t timeout_s);

/**
 * Has a unit store the settings of preview sync `seq`, which it takes only
 * while it holds the preview; it reports `MXR_OSD_SYNC_STATE_DONE`. The
 * preview is answered no further. Refused as `mxr_send_osd_preview()` is for
 * the unit.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_commit_osd_preview(const mxr_remote_t *remote, mxr_uid_t device, uint16_t seq);

/**
 * Has a unit put its stored settings back in place of preview sync `seq`,
 * at any time during that sync: one that has not begun the preview yet ends
 * the sync without writing a setting. It reports
 * `MXR_OSD_SYNC_STATE_REVERTED`. The preview is answered no further. Refused
 * as `mxr_send_osd_preview()` is for the unit.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_revert_osd_preview(const mxr_remote_t *remote, mxr_uid_t device, uint16_t seq);

/**
 * Asks for an overlay sync of this client's own, copying `what`
 * (`MXR_OSD_SYNC_WHAT_*`), as a unit does: the controller answers with a sync
 * naming this client, read with `mxr_osd_sync()` on its sender. For 10 s
 * after, a sync naming this client is read from any device.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_osd_sync(const mxr_remote_t *remote, uint8_t what);

/**
 * Reports to `source` how this client gets on with taking its sync
 * `report->seq`, as a unit does at each stage: `state` taking, done or failed,
 * with `written`, `refused` and a `reason` cut to 63 bytes. The source lists
 * it among the units that took the sync.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for a null report or a reason that is not
 * NUL-terminated UTF-8, `MXR_ERR_UNKNOWN_DEVICE` for a source not heard.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `report` is
 * null or readable.
 */
mxr_result_t mxr_send_osd_report(const mxr_remote_t *remote,
                                 mxr_uid_t source,
                                 const mxr_osd_sync_report_t *report);

/**
 * Asks `source` for the settings of its sync `seq` named in `missing`, `count`
 * indexes each below 128, as a unit taking that sync does. Each arrives at
 * `on_osd_sync_setting_received`, for the last `MXR_OSD_SETTINGS_ASKED` syncs
 * asked about. A source whose latest sync is another answers with a new sync
 * copying `what`.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for an index of 128 or more,
 * `MXR_ERR_UNKNOWN_DEVICE` for a source not heard.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `missing`
 * is null with `count` zero or points at `count` indexes.
 */
mxr_result_t mxr_request_osd_settings(const mxr_remote_t *remote,
                                      mxr_uid_t source,
                                      uint16_t seq,
                                      uint8_t what,
                                      const uint16_t *missing,
                                      size_t count);

/**
 * Stops holding the overlay sync this client sent, and hands the overlay
 * sync manager's part back to the controller. Units keep what they took.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_clear_osd_sync(const mxr_remote_t *remote);

/**
 * Fills `out` with what is known about a device.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_device_info_t`].
 */
mxr_result_t mxr_device(const mxr_remote_t *remote, mxr_uid_t uid, mxr_device_info_t *out);

/**
 * Fills `out` with what is known about a bay.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_bay_info_t`].
 */
mxr_result_t mxr_bay(const mxr_remote_t *remote, mxr_bay_uid_t bay, mxr_bay_info_t *out);

/**
 * Fills `out` with the signal a bay measures.
 *
 * Fails with `MXR_ERR_NOT_REPORTED` on a bay that has sent no signal report.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_signal_details_t`].
 */
mxr_result_t mxr_bay_signal_details(const mxr_remote_t *remote,
                                    mxr_bay_uid_t bay,
                                    mxr_signal_details_t *out);

/**
 * Writes the power state a command asked for and the unit behind a bay has not
 * reported yet, `MXR_POWER_UNKNOWN` with no command under way. `on_bay_update`
 * announces its start and its end.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_power_status_t`].
 */
mxr_result_t mxr_bay_power_transition(const mxr_remote_t *remote,
                                      mxr_bay_uid_t bay,
                                      mxr_power_status_t *out);

/**
 * Writes the audio clip level a bay last reported: zero when clipping ended,
 * any other value while it lasts. `on_bay_update` announces its changes.
 *
 * Returns `MXR_ERR_NOT_REPORTED` until the first report, and again once the
 * device went offline or may have restarted. A device sends the level only
 * when it changes, so one whose report of the end was lost reads as clipping
 * until its next report.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable `uint8_t`.
 */
mxr_result_t mxr_bay_clip_level(const mxr_remote_t *remote, mxr_bay_uid_t bay, uint8_t *out);

/**
 * Fills `out` with the audio a bay's signal report describes.
 *
 * Separate from `mxr_bay_signal_details()` because a report can carry video
 * and no audio: the video block is filled in whenever there is a signal,
 * while the audio block appears only once the source claims one. Fails with
 * `MXR_ERR_NOT_REPORTED` where the report carried none.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_audio_details_t`].
 */
mxr_result_t mxr_bay_audio_details(const mxr_remote_t *remote,
                                   mxr_bay_uid_t bay,
                                   mxr_audio_details_t *out);

/**
 * Copies the EDID a device last reported into `out`.
 *
 * `output` picks the EDID of the display on the device's output over the one
 * the device presents to the source on its input. Ask for one with
 * `mxr_request_edid()`; until a device has answered, or been overheard
 * answering a peer, this fails with `MXR_ERR_NOT_REPORTED`.
 *
 * `cap` must be at least `MXR_EDID_LEN`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at `cap` writable
 * bytes.
 */
mxr_result_t mxr_device_edid(const mxr_remote_t *remote,
                             mxr_uid_t device,
                             bool output,
                             uint8_t *out,
                             size_t cap);

/**
 * Fills `out` with an amplifier zone's settings.
 *
 * Fails with `MXR_ERR_NOT_REPORTED` on a bay that is not an amplifier zone or
 * has not reported its settings.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_amp_zone_settings_t`].
 */
mxr_result_t mxr_bay_amp_settings(const mxr_remote_t *remote,
                                  mxr_bay_uid_t bay,
                                  mxr_amp_zone_settings_t *out);

/**
 * Writes a device's bays in port order, and returns how many there are.
 *
 * Returns the full count even when it exceeds `cap`, so calling with `cap`
 * zero sizes the buffer. Returns zero for a device never heard from.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_bay_uid_t`].
 */
size_t mxr_device_bays(const mxr_remote_t *remote, mxr_uid_t uid, mxr_bay_uid_t *out, size_t cap);

/**
 * Writes the inputs whose video an output can show, in port order, and
 * returns how many there are: those of its own device, mesh bays included,
 * that carry video and are not hidden.
 *
 * It lists what the device has, not what a user is to be offered: an input
 * stays listed while its unit is offline or advertises no streams, and when
 * `mxr_bay_filtered()` names its unit. Zero for an input, and until the device
 * has reported its bays.
 *
 * Returns the full count even when it exceeds `cap`, so calling with `cap`
 * zero sizes the buffer.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_bay_uid_t`].
 */
size_t mxr_available_video_sources(const mxr_remote_t *remote,
                                   mxr_bay_uid_t output,
                                   mxr_bay_uid_t *out,
                                   size_t cap);

/**
 * Writes the inputs whose audio an output can play, and returns how many
 * there are: as `mxr_available_video_sources()`, with the audio inputs.
 *
 * An input fed by an output of another device, as an amplifier's by a OneIP
 * receiver, also brings in what that output can play, listed ahead of the
 * input itself. Each source is listed once.
 *
 * Returns the full count even when it exceeds `cap`, so calling with `cap`
 * zero sizes the buffer.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_bay_uid_t`].
 */
size_t mxr_available_audio_sources(const mxr_remote_t *remote,
                                   mxr_bay_uid_t output,
                                   mxr_bay_uid_t *out,
                                   size_t cap);

/**
 * Writes the temperatures a device reports, in its own order, in degrees
 * Celsius, and returns how many there are. A sensor the device failed to read
 * reports -55.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable bytes.
 */
size_t mxr_device_temperatures(const mxr_remote_t *remote, mxr_uid_t uid, int8_t *out, size_t cap);

/**
 * Writes the devices whose signals a bay refuses, and returns how many there
 * are.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_uid_t`].
 */
size_t mxr_bay_filtered(const mxr_remote_t *remote, mxr_bay_uid_t bay, mxr_uid_t *out, size_t cap);

/**
 * Writes what the source on an input is showing, in the order it is meant
 * to be shown, and returns how many fields there are.
 *
 * Zero means the input shows nothing now. Its unit reports this whenever it
 * changes, announced through `on_bay_update`, and keeps it while the source
 * has no signal, so check `mxr_bay_info_t.signal_detected` before showing
 * it.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_bay_content_field_t`].
 */
size_t mxr_bay_content(const mxr_remote_t *remote,
                       mxr_bay_uid_t bay,
                       mxr_bay_content_field_t *out,
                       size_t cap);

/**
 * Asks every device which units this client can replace.
 *
 * Every controller answers with its offline units, and every member whose
 * controller is offline with that controller; `mxr_mesh_replaceable()` then
 * reads them. A unit lists none until its controller has been up 120 s, and
 * a device without the mesh module answers nothing. A call within 2 s of
 * the last sends nothing, as the answers to that one are still arriving.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_query_mesh_replaceable(const mxr_remote_t *remote);

/**
 * Writes the units this client can ask to replace, as listed in the last
 * 30 s, and returns how many there are. A unit several members list appears
 * once.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_mesh_replaceable_t`].
 */
size_t mxr_mesh_replaceable(const mxr_remote_t *remote, mxr_mesh_replaceable_t *out, size_t cap);

/**
 * Asks `lister` to replace `unit` with this client: the device takes over
 * the unit's bays, their names and routes, and its kept settings. The answer
 * is not reported through C.
 *
 * Asking a member to replace its offline controller makes it send the
 * controller's kept settings, which `mxr_mesh_config()` then reads. Taking
 * over is then this client's own: promoting itself to controller in place
 * of the old one, and having the members replace it
 * (`mxr_send_mesh_operation()`).
 *
 * `MXR_ERR_NOT_REPORTED` when `lister` has not listed `unit` in the last
 * 30 s, `MXR_ERR_INVALID_ARGUMENT` while this client follows a mesh
 * controller or is on a default serial, and `MXR_ERR_UNSUPPORTED` when it
 * lacks a OneIP source, OneIP sink or multiviewer feature `unit` has.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_mesh_replace(const mxr_remote_t *remote, mxr_uid_t lister, mxr_uid_t unit);

/**
 * Answers a unit's query with the units this client, as controller, can have
 * replaced, or with its offline controller, as a member. An empty list is
 * sent all the same.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for more than `MXR_MESH_REPLACE_UNITS_MAX`
 * units, or a name without a NUL in its field.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `units` is
 * null or points at `count` units.
 */
mxr_result_t mxr_send_mesh_replaceable(const mxr_remote_t *remote,
                                       mxr_uid_t to,
                                       bool offline_controller,
                                       const mxr_mesh_replace_unit_t *units,
                                       size_t count);

/**
 * Answers a unit's request to replace `unit` with it; `result` is
 * `MXR_MESH_REPLACE_*`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_send_mesh_replace_result(const mxr_remote_t *remote,
                                          mxr_uid_t to,
                                          mxr_uid_t unit,
                                          uint8_t result);

/**
 * Fills `out` with the length and crc32 of a unit's kept settings, as it
 * last announced them. `MXR_ERR_NOT_REPORTED` until it has.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_mesh_config_digest_t`.
 */
mxr_result_t mxr_mesh_config_digest(const mxr_remote_t *remote,
                                    mxr_uid_t uid,
                                    mxr_mesh_config_digest_t *out);

/**
 * Fills `out` with who last sent `subject`'s kept settings whole, and how
 * many there are. `MXR_ERR_NOT_REPORTED` until a device has; ask for them
 * with `mxr_request_mesh_config()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_mesh_config_t`.
 */
mxr_result_t mxr_mesh_config(const mxr_remote_t *remote, mxr_uid_t subject, mxr_mesh_config_t *out);

/**
 * Writes `subject`'s kept settings, as a device last sent them whole, and
 * returns how many there are: none until one has.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_mesh_setting_t`].
 */
size_t mxr_mesh_config_settings(const mxr_remote_t *remote,
                                mxr_uid_t subject,
                                mxr_mesh_setting_t *out,
                                size_t cap);

/**
 * Asks `holder` for the kept settings of `subject`: its own when `subject`
 * is `holder`, otherwise the copy it keeps. A controller keeps one of every
 * member, and a member one of its controller. `mxr_mesh_config()` reads them
 * once they arrive; a device keeping no copy answers nothing.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_mesh_config(const mxr_remote_t *remote,
                                     mxr_uid_t holder,
                                     mxr_uid_t subject);

/**
 * Announces the length and crc32 of this client's own kept settings to every
 * device, as a unit in a mesh does every 60 s.
 *
 * `MXR_ERR_INVALID_ARGUMENT` while this client follows no mesh controller,
 * and for settings no unit takes: a name or value of more than 255 bytes, or
 * more than `MXR_MESH_CONFIG_MAX` bytes together.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `settings`
 * is null or points at `count` settings.
 */
mxr_result_t mxr_send_mesh_config_hello(const mxr_remote_t *remote,
                                        const mxr_mesh_setting_t *settings,
                                        size_t count);

/**
 * Sends `to` the kept settings of `subject`, as the answer to its request:
 * this client's own when `subject` is this client, otherwise the copy it
 * keeps.
 *
 * `MXR_ERR_INVALID_ARGUMENT` for settings no unit takes, as
 * `mxr_send_mesh_config_hello()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `settings`
 * is null or points at `count` settings.
 */
mxr_result_t mxr_send_mesh_config(const mxr_remote_t *remote,
                                  mxr_uid_t to,
                                  mxr_uid_t subject,
                                  const mxr_mesh_setting_t *settings,
                                  size_t count);

/**
 * Has a member of the mesh this client controls take `settings` as its kept
 * settings: it sets every one named, resets every other kept one to its
 * default, and answers with the settings it then has. A member whose
 * settings changed restarts 3 s later.
 *
 * `MXR_ERR_NOT_REPORTED` until the member has reported its controller,
 * `MXR_ERR_INVALID_ARGUMENT` when that is not this client, and for settings
 * no unit takes, as `mxr_send_mesh_config_hello()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `settings`
 * is null or points at `count` settings.
 */
mxr_result_t mxr_send_mesh_config_set(const mxr_remote_t *remote,
                                      mxr_uid_t member,
                                      const mxr_mesh_setting_t *settings,
                                      size_t count);

/**
 * Marks the setup of mesh member `member` alone completed, or not, as its
 * controller does: `mxr_set_mesh_setup_completed()` marks every unit that
 * hears it, as its frame names no unit.
 *
 * A member takes it only from its own controller, and only one whose mesh
 * module knows it; any other unit drops it unread. Nothing reports it taken
 * except the member's next hello, which carries
 * `MXR_FEATURE_SETUP_COMPLETED` as marked.
 *
 * A controller marking its mesh's setup completed marks the members of that
 * moment, and sends this to one that missed it: offline at the time, or
 * still booting without its controller known or its module loaded, so it is
 * sent again until the hello shows it. A replacement takes the mark of the
 * unit it replaced. A member added later is marked only with its own setup.
 * Which members carry a mark is the caller's to keep.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_member_setup_completed(const mxr_remote_t *remote,
                                            mxr_uid_t member,
                                            bool completed);

/**
 * Asks `holder` for the numbering of controller `subject`: which unit owns
 * each of its bays. A controller answers for itself; a member with the copy
 * it keeps of its controller's, also once that controller is offline.
 * `mxr_mesh_bays()` reads it once it arrives; a device keeping none answers
 * nothing.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_mesh_bays(const mxr_remote_t *remote, mxr_uid_t holder, mxr_uid_t subject);

/**
 * Writes controller `subject`'s numbering, as a device last sent it whole,
 * and returns how many bays it holds: none until one has.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_mesh_bay_t`].
 */
size_t mxr_mesh_bays(const mxr_remote_t *remote,
                     mxr_uid_t subject,
                     mxr_mesh_bay_t *out,
                     size_t cap);

/**
 * Sends `to` the numbering of controller `subject`: this client's own when
 * `subject` is this client, otherwise the copy it keeps.
 * `MXR_ERR_INVALID_ARGUMENT` for more than `MXR_MESH_BAYS_MAX` bays.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `bays` is
 * null or points at `count` bays.
 */
mxr_result_t mxr_send_mesh_bays(const mxr_remote_t *remote,
                                mxr_uid_t to,
                                mxr_uid_t subject,
                                const mxr_mesh_bay_t *bays,
                                size_t count);

/**
 * Fills `out` with the `CONTROLLER_STATE` hello device `uid` last sent.
 * `MXR_ERR_NOT_REPORTED` until it has sent one; a device that has is a
 * dedicated controller.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_controller_hello_t`.
 */
mxr_result_t mxr_controller_hello(const mxr_remote_t *remote,
                                  mxr_uid_t uid,
                                  mxr_controller_hello_t *out);

/**
 * Sets the role (`MXR_CONTROLLER_ROLE_*`) and the primary this client's
 * `CONTROLLER_STATE` hello carries as a dedicated controller
 * (`dedicated_controller` in its config), and sends it at once when they
 * changed. `MXR_ERR_INVALID_ARGUMENT` on a client that isn't one.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_set_controller_role(const mxr_remote_t *remote, uint8_t role, mxr_uid_t primary);

/**
 * Sets the parts of this client's state as a dedicated controller, `count`
 * of them: its hello then lists each part's length and crc32 under
 * `generation`, and goes at once when either changed. A request from
 * another dedicated controller of this client's mesh, or the one
 * `mxr_allow_controller_state()` names, is answered from them. The library
 * keeps its own copies. `MXR_ERR_INVALID_ARGUMENT` on a client that isn't a
 * dedicated controller, for more than `MXR_CONTROLLER_PARTS_MAX` parts, or a
 * part listed twice.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`. `parts` is null
 * with `count` 0, or points at `count` entries, each `bytes` null with `len`
 * 0 or pointing at `len` readable bytes.
 */
mxr_result_t mxr_set_controller_parts(const mxr_remote_t *remote,
                                      uint32_t generation,
                                      const mxr_controller_part_data_t *parts,
                                      size_t count);

/**
 * Also takes `CONTROLLER_STATE` requests and data from `uid`, a dedicated
 * controller of no mesh of this client's: one this client is replacing a
 * router of its mesh with. The all-zero uid takes them only from this
 * client's mesh again.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_allow_controller_state(const mxr_remote_t *remote, mxr_uid_t uid);

/**
 * Pulls `part` of device `from`'s state `generation`, which its hello lists
 * with `length` and `crc`, in place of a pull of the same part under way. It
 * arrives at `on_controller_part_received`, or the pull ends at
 * `on_controller_part_failed`. `MXR_ERR_UNKNOWN_DEVICE` for a device not
 * online.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_pull_controller_part(const mxr_remote_t *remote,
                                      mxr_uid_t from,
                                      uint8_t part,
                                      uint32_t generation,
                                      uint32_t length,
                                      uint32_t crc);

/**
 * Writes the metadata of a port, `unit`'s input or its output, as this
 * client holds it, and returns how many fields it has: 0 when it holds
 * none.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_port_metadata_field_t`].
 */
size_t mxr_port_metadata(const mxr_remote_t *remote,
                         mxr_uid_t unit,
                         bool input,
                         mxr_port_metadata_field_t *out,
                         size_t cap);

/**
 * Sets the metadata of a port, `unit`'s input or its output, as the API of
 * the unit serving it does: `fields` in the order given, none removing the
 * port's metadata. When that changes what this client holds, the
 * generation goes up by one; as controller this client also sends the
 * port's metadata to every unit at once and its index 1 s later, and its
 * members take them. A unit in no mesh keeps it alone.
 *
 * `MXR_ERR_INVALID_ARGUMENT` while this client follows another unit as its
 * controller, whose API it is, and for metadata no unit takes: more than
 * `MXR_PORT_METADATA_FIELDS_MAX` fields or `MXR_PORT_METADATA_MAX` bytes,
 * an invalid key or value, or a key set twice.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `fields`
 * is null or points at `count` fields.
 */
mxr_result_t mxr_set_port_metadata(const mxr_remote_t *remote,
                                   mxr_uid_t unit,
                                   bool input,
                                   const mxr_port_metadata_field_t *fields,
                                   size_t count);

/**
 * Asks `holder` for the metadata of a port, `unit`'s input or its output.
 * Every unit answers with what it holds, and the answer is taken from
 * `holder` for 30 s; `mxr_port_metadata()` then reads it.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
mxr_result_t mxr_request_port_metadata(const mxr_remote_t *remote,
                                       mxr_uid_t holder,
                                       mxr_uid_t unit,
                                       bool input);

/**
 * The generation of the port metadata this client holds, 0 for a null
 * handle: a controller raises it by one on every change, and a unit takes
 * it from the index it last took whole. What a controller persists, with
 * `mxr_port_metadata_rows()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`.
 */
uint32_t mxr_port_metadata_generation(const mxr_remote_t *remote);

/**
 * Writes every field of the port metadata this client holds, port by port,
 * and returns how many there are.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_port_metadata_row_t`].
 */
size_t mxr_port_metadata_rows(const mxr_remote_t *remote, mxr_port_metadata_row_t *out, size_t cap);

/**
 * Replaces all the port metadata this client holds with `rows` at
 * `generation`, as a unit loads what it persisted; best before
 * `mxr_remote_start()`. Consecutive rows of one port are its fields, in
 * order. Nothing is reported or sent for it, but as controller this client
 * sends its index within 1 s.
 *
 * `MXR_ERR_INVALID_ARGUMENT`, holding what it held, for a port whose rows
 * are not consecutive, or for a field `mxr_set_port_metadata()` refuses
 * other than a key set twice.
 *
 * # Safety
 *
 * `remote` is null or a live handle from `mxr_remote_new()`, and `rows` is
 * null or points at `count` rows.
 */
mxr_result_t mxr_restore_port_metadata(const mxr_remote_t *remote,
                                       uint32_t generation,
                                       const mxr_port_metadata_row_t *rows,
                                       size_t count);

/**
 * Creates a client, without opening a socket yet.
 *
 * `config` may be null for the defaults. `callbacks` may be null, and so may
 * any member of it: an event with no function pointer is dropped. `userdata`
 * is passed back to every callback and is never examined.
 *
 * Returns null on failure, with the reason in
 * `mxr_last_error()`. The client must be released with
 * `mxr_remote_free()`.
 *
 * # Safety
 *
 * `config` and `callbacks` are null or point at initialised structs that
 * outlive the call, and every string in them is NUL-terminated. `userdata`
 * must remain valid, and safe to use from the library's own threads, until
 * `mxr_remote_free()` returns.
 */
mxr_remote_t *mxr_remote_new(const mxr_config_t *config,
                             const mxr_callbacks_t *callbacks,
                             void *userdata);

/**
 * Opens the socket and starts the receive and timer threads.
 *
 * # Safety
 *
 * `remote` is null or a handle from `mxr_remote_new()` that has not been
 * freed.
 */
mxr_result_t mxr_remote_start(const mxr_remote_t *remote);

/**
 * Stops the threads and closes the socket. Idempotent.
 *
 * A handle that has been closed can be freed but not restarted.
 *
 * # Safety
 *
 * `remote` is null or a handle from `mxr_remote_new()` that has not been
 * freed.
 */
void mxr_remote_close(const mxr_remote_t *remote);

/**
 * Closes the client and releases it. Null is ignored.
 *
 * This waits for the receive and timer threads to finish, so a callback
 * running when it is called returns before it does - which means calling it
 * from inside a callback would deadlock.
 *
 * # Safety
 *
 * `remote` is null or a handle from `mxr_remote_new()` that has not already
 * been freed, and no other thread is using it.
 */
void mxr_remote_free(mxr_remote_t *remote);

/**
 * Writes this client's own identifier.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_uid_t`].
 */
mxr_result_t mxr_remote_uid(const mxr_remote_t *remote, mxr_uid_t *out);

/**
 * Writes the name this client advertises.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at `cap` writable bytes.
 */
mxr_result_t mxr_remote_name(const mxr_remote_t *remote, char *out, size_t cap);

/**
 * Changes the name this client advertises, which was `mxr_config_t::name`
 * until then. A change is announced at once when running.
 *
 * A hello carries the first 16 characters. Every name set is kept until this
 * client is freed.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `name` is null or a NUL-terminated
 * UTF-8 string.
 */
mxr_result_t mxr_remote_set_name(const mxr_remote_t *remote, const char *name);

/**
 * Sets the mesh controller this client announces it follows: the zero uid
 * for none, and its own uid while it is the controller.
 *
 * The hello then announces mesh membership while there is one, and the mesh
 * controller role while it is this client and
 * `mxr_remote_set_mesh_bays_mapped()` says it has bays. Only the announcement
 * changes:
 * membership reports, and the units that follow this client, are the
 * caller's to keep in step. A change is announced at once.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_remote_set_mesh_controller(const mxr_remote_t *remote, mxr_uid_t controller);

/**
 * Sets whether the caller has mesh bays mapped: the inputs and outputs of the
 * units in its mesh, which a controller keeps.
 *
 * A unit announces the mesh controller role only while it is its own
 * controller and has bays mapped, so a freshly promoted controller with none
 * does not, and neither does this client until this is set. A change is
 * announced at once.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_remote_set_mesh_bays_mapped(const mxr_remote_t *remote, bool mapped);

/**
 * Sets whether this client's own setup is completed, which its hello
 * announces as `MXR_FEATURE_SETUP_COMPLETED`, as a unit's does. A change is
 * announced at once.
 *
 * It marks only this client. `mxr_set_mesh_setup_completed()` marks the
 * units that hear it.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_remote_set_setup_completed(const mxr_remote_t *remote, bool completed);

/**
 * Writes the features this client announces in its hello as of now, as
 * `MXR_FEATURE_*` bits: what a peer lists it with.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `uint32_t`.
 */
mxr_result_t mxr_remote_features(const mxr_remote_t *remote, uint32_t *out);

/**
 * Writes the mesh controller this client announces it follows, zero for
 * none.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_uid_t`].
 */
mxr_result_t mxr_remote_mesh_controller(const mxr_remote_t *remote, mxr_uid_t *out);

/**
 * Writes the address this client sends to.
 *
 * Fails with `MXR_ERR_NOT_CONNECTED` before `mxr_remote_start()`. `ip` needs
 * [`MXR_IP_STRING_LEN`] bytes; either output may be null to skip it.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `ip` is null or points at `cap` writable
 * bytes, and `port` is null or points at a writable `uint16_t`.
 */
mxr_result_t mxr_remote_target(const mxr_remote_t *remote, char *ip, size_t cap, uint16_t *port);

/**
 * Writes how many frames from other senders have parsed since
 * `mxr_remote_start()`.
 *
 * It separates a mesh with nothing on it from an interface nothing is on: a
 * client that has discovered no device but is counting frames is hearing
 * traffic it cannot get answers from, which on a multi-homed host is what a
 * wrong `mxr_config_t::local_ip` looks like. Frames this client sent are not
 * counted, because the host loops its own multicast back whichever interface
 * was selected.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `uint64_t`.
 */
mxr_result_t mxr_frames_received(const mxr_remote_t *remote, uint64_t *out);

/**
 * Writes every device heard from, in the order a unit lists them - the
 * `mxr_device_tree()` walk without this client - and returns how many there
 * are.
 *
 * A device silent for three times the window that takes it offline is
 * forgotten, as a unit forgets one, and one heard after that is listed last.
 *
 * Returns the full count even when it exceeds `cap`, so calling with `cap`
 * zero sizes the buffer. Returns zero on a null handle.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_uid_t`].
 */
size_t mxr_devices(const mxr_remote_t *remote, mxr_uid_t *out, size_t cap);

/**
 * Writes every device heard from and this client, as a unit keeps its
 * registry: a tree walked depth first, a parent before its children, each
 * with its depth. Returns how many there are.
 *
 * This client heads the root, and each device joins the end of it when first
 * heard. A device another one's topology report lists moves to the end of
 * that one's children, unless it is below it already, and back to the end of
 * the root once a later report leaves it out. Only a report differing byte
 * for byte from that device's last reshapes the tree, and only for devices
 * registered by then; a device not registered is skipped. A device the sender
 * sits below, the sender itself included, stays where it is. A forgotten
 * device's children move to the end of its parent's.
 *
 * Returns the full count even when it exceeds `cap`, so calling with `cap`
 * zero sizes the buffer. Returns zero on a null handle.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_device_tree_entry_t`].
 */
size_t mxr_device_tree(const mxr_remote_t *remote, mxr_device_tree_entry_t *out, size_t cap);

/**
 * Finds a device by its serial number.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `serial` is a NUL-terminated string, and
 * `out` points at a writable [`mxr_uid_t`].
 */
mxr_result_t mxr_device_by_serial(const mxr_remote_t *remote, const char *serial, mxr_uid_t *out);

/**
 * Finds a device by serial number, name or identifier, in that order.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `name` is a NUL-terminated string, and
 * `out` points at a writable [`mxr_uid_t`].
 */
mxr_result_t mxr_resolve_device(const mxr_remote_t *remote, const char *name, mxr_uid_t *out);

/**
 * Finds a bay on a device by the name the device gives its port.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `port_name` is a NUL-terminated string,
 * and `out` points at a writable [`mxr_bay_uid_t`].
 */
mxr_result_t mxr_bay_by_name(const mxr_remote_t *remote,
                             mxr_uid_t device,
                             const char *port_name,
                             mxr_bay_uid_t *out);

/**
 * Finds the source bay advertising a multicast group.
 *
 * `audio` picks which of the bay's two streams the address is matched
 * against.
 *
 * # Safety
 *
 * `remote` is null or a live handle, `ip` is a NUL-terminated string, and
 * `out` points at a writable [`mxr_bay_uid_t`].
 */
mxr_result_t mxr_bay_by_stream_ip(const mxr_remote_t *remote,
                                  const char *ip,
                                  bool audio,
                                  mxr_bay_uid_t *out);

/**
 * Reopens the sockets on a different interface, selected by address.
 *
 * `local_ip` may be null to let the host choose again.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `local_ip` is null or a
 * NUL-terminated string.
 */
mxr_result_t mxr_remote_update_config(const mxr_remote_t *remote, const char *local_ip);

/**
 * Replaces the interfaces, by name, this client only announces itself on,
 * announcing on them at once when running. `count` zero, with `names` null
 * or not, announces on none.
 *
 * Each hello goes there to both endpoints a unit has, from a socket that is
 * never read; nothing arriving there is taken. The `CONTROLLER_STATE` hello
 * of a `dedicated_controller` does not, since a unit hearing it refuses
 * every other controller's promotion. The hello there leaves out
 * `MXR_FEATURE_MANAGER`, `MXR_FEATURE_MESH_MASTER` and
 * `MXR_FEATURE_OSD_SYNC`, which invite a unit to act on this client. Each
 * interface is followed at its current address and skipped while it has
 * none.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `names` is null or points at
 * `count` NUL-terminated strings.
 */
mxr_result_t mxr_remote_set_announce_interfaces(const mxr_remote_t *remote,
                                                const char *const *names,
                                                size_t count);

/**
 * Asks every device on the network to announce itself.
 *
 * # Safety
 *
 * `remote` is null or a live handle.
 */
mxr_result_t mxr_discover(const mxr_remote_t *remote);

/**
 * Fills `out` with a device's OneIP statistics.
 *
 * A device sends these only while subscribed; see
 * `mxr_subscribe_v2ip_stats()`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_v2ip_stats_t`].
 */
mxr_result_t mxr_v2ip_stats(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_stats_t *out);

/**
 * Fills `out` with a OneIP device's own encoder configuration.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_v2ip_details_t`].
 */
mxr_result_t mxr_v2ip_details(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_details_t *out);

/**
 * Fills `out` with the streams a OneIP sink is subscribed to.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_v2ip_sink_t`].
 */
mxr_result_t mxr_v2ip_sink(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_sink_t *out);

/**
 * Fills `out` with what a OneIP device's video processor supports.
 *
 * Reports `MXR_ERR_NOT_REPORTED` while the device has not said: a processor
 * that has yet to answer and one with none of the optional commands send the
 * same empty mask, so neither is reported as a capability set.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `uint64_t`.
 */
mxr_result_t mxr_v2ip_features(const mxr_remote_t *remote, mxr_uid_t uid, uint64_t *out);

/**
 * Fills `out` with a OneIP device's settings.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported any. A change
 * is announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_device_settings_t`.
 */
mxr_result_t mxr_v2ip_device_settings(const mxr_remote_t *remote,
                                      mxr_uid_t uid,
                                      mxr_v2ip_device_settings_t *out);

/**
 * Fills `out` with a OneIP device's power save settings.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported any settings;
 * `mxr_v2ip_device_settings()` says which of these it has.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_power_save_t`.
 */
mxr_result_t mxr_v2ip_power_save(const mxr_remote_t *remote,
                                 mxr_uid_t uid,
                                 mxr_v2ip_power_save_t *out);

/**
 * Fills `out` with a OneIP device's PTP settings.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported any settings;
 * `mxr_v2ip_device_settings()` says which of these it has.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_ptp_settings_t`.
 */
mxr_result_t mxr_v2ip_ptp_settings(const mxr_remote_t *remote,
                                   mxr_uid_t uid,
                                   mxr_v2ip_ptp_settings_t *out);

/**
 * Fills `out` with the time zone a device announced for its mesh.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until it has announced one; the mesh
 * controller does with every periodic broadcast. A change is announced
 * through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_time_zone_t`.
 */
mxr_result_t mxr_time_zone(const mxr_remote_t *remote, mxr_uid_t uid, mxr_time_zone_t *out);

/**
 * Fills `out` with a device's clock as of now, in seconds since 1970 UTC:
 * the time it last announced, advanced by how long ago that arrived.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until it has announced one; the mesh
 * controller does with every periodic broadcast once its clock is set.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `uint64_t`.
 */
mxr_result_t mxr_device_clock(const mxr_remote_t *remote, mxr_uid_t uid, uint64_t *out);

/**
 * Fills `out` with the VLAN configuration a OneIP device last reported.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported one. A change
 * is announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_vlan_t`.
 */
mxr_result_t mxr_v2ip_vlan(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_vlan_t *out);

/**
 * Fills `out` with the health and IP configuration a unit last reported.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the unit has reported them. A change
 * is announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_unit_status_t`.
 */
mxr_result_t mxr_unit_status(const mxr_remote_t *remote, mxr_uid_t uid, mxr_unit_status_t *out);

/**
 * Reports this client's own health and IP configuration to every device, as
 * a unit does. A mesh controller that runs no update checks of its own passes
 * its members' `MXR_UNIT_FIRMWARE_UPGRADE` and `MXR_UNIT_FPGA_UPGRADE` on
 * this way.
 *
 * Every field of `status` is sent; an empty address is 0.0.0.0, and no power
 * save level is reported. `MXR_ERR_INVALID_ARGUMENT` for a null `status`, an
 * address that isn't one, more than `MXR_UNIT_MAX_TEMPERATURES`
 * temperatures, and a status message that isn't NUL-terminated UTF-8 of at
 * most 48 bytes.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `status` is null or points at a
 * readable `mxr_unit_status_t`.
 */
mxr_result_t mxr_send_unit_status(const mxr_remote_t *remote, const mxr_unit_status_t *status);

/**
 * Fills `out` with the level a OneIP device powers down to in power save,
 * `MXR_V2IP_POWER_SAVE_LEVEL_*`, which the device picks itself.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported any settings;
 * `mxr_v2ip_device_settings()` says whether it has this one.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable byte.
 */
mxr_result_t mxr_v2ip_power_save_level(const mxr_remote_t *remote, mxr_uid_t uid, uint8_t *out);

/**
 * Fills `out` with how a OneIP device paces its PTP messages.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported any settings;
 * `mxr_v2ip_device_settings()` says which of these it has.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_ptp_messages_t`.
 */
mxr_result_t mxr_v2ip_ptp_messages(const mxr_remote_t *remote,
                                   mxr_uid_t uid,
                                   mxr_v2ip_ptp_messages_t *out);

/**
 * Fills `out` with how a OneIP device's output mixes down to stereo.
 *
 * Reports `MXR_ERR_NOT_REPORTED` while the device reports no downmix: until
 * its video processor has answered for it, and always for one whose output
 * cannot mix down. A change is announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_downmix_t`.
 */
mxr_result_t mxr_v2ip_downmix(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_downmix_t *out);

/**
 * Writes the locale a OneIP device runs, by its name, such as `NL_NL`,
 * NUL-terminated and cut to `cap` bytes. `MXR_V2IP_LOCALE_LEN` bytes hold
 * every name.
 *
 * Reports `MXR_ERR_NOT_REPORTED` while the device reports no locale, and
 * always for one whose firmware has none. A change is announced through
 * `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at `cap` writable
 * bytes.
 */
mxr_result_t mxr_v2ip_locale(const mxr_remote_t *remote, mxr_uid_t uid, char *out, size_t cap);

/**
 * Writes the multicast group a OneIP device sends its live preview to, on
 * `MXR_V2IP_PREVIEW_PORT`, as RFC 2435 RTP/JPEG. `ip` needs
 * `MXR_IP_STRING_LEN` bytes.
 *
 * Reports `MXR_ERR_NOT_REPORTED` while the device reports no group, and
 * always for one whose firmware has no preview. Only the device's own report
 * names it. A change is announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `ip` is null or points at `cap`
 * writable bytes.
 */
mxr_result_t mxr_v2ip_preview(const mxr_remote_t *remote, mxr_uid_t uid, char *ip, size_t cap);

/**
 * Fills `out` with what a OneIP output last reported playing from a session
 * description.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the output has reported; it does when
 * that changes, at least once a minute, and when asked with
 * `mxr_request_v2ip_sink_sdp()`. A change is announced through
 * `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_sink_sdp_t`.
 */
mxr_result_t mxr_v2ip_sink_sdp(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_sink_sdp_t *out);

/**
 * Writes the session description a OneIP output last reported playing, and
 * returns its length in bytes.
 *
 * The text carries no terminator. Returns the full length even when it
 * exceeds `cap`, so calling with `cap` zero sizes the buffer. Reports
 * `MXR_ERR_NOT_REPORTED` and returns 0 until the output has reported one,
 * and once it reports playing none. An output reports one when it starts a
 * stream other than by its mesh controller's command, and when asked with
 * `mxr_request_v2ip_sink_description()`. A change is announced through
 * `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable bytes.
 */
size_t mxr_v2ip_sink_description(const mxr_remote_t *remote, mxr_uid_t uid, char *out, size_t cap);

/**
 * Fills `out` with how a OneIP source unit's streams are encrypted, as it
 * last reported it.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the unit has reported since its hello
 * last showed it may have restarted: it was offline, its reboot toggle
 * flipped, or it is about to reboot. It reports when that changes, at least
 * once a minute, and when asked with `mxr_request_v2ip_privacy()`. A change is announced through
 * `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_privacy_t`.
 */
mxr_result_t mxr_v2ip_privacy(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_privacy_t *out);

/**
 * Fills `out` with the overlay sync a management unit last sent.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until it has sent one. A new sync is
 * announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_osd_sync_t`.
 */
mxr_result_t mxr_osd_sync(const mxr_remote_t *remote, mxr_uid_t uid, mxr_osd_sync_t *out);

/**
 * Fills `out` with how a unit last reported getting on with an overlay
 * sync. Match it to the sync by `seq` and the sync's source.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the unit has reported. A change is
 * announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_osd_sync_report_t`.
 */
mxr_result_t mxr_osd_sync_report(const mxr_remote_t *remote,
                                 mxr_uid_t uid,
                                 mxr_osd_sync_report_t *out);

/**
 * Fills `out` with the message on a unit's output, as the unit last
 * reported it to this client.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until it has. A unit reports it only when
 * asked with `mxr_request_osd_message()` or written to, and a change is
 * announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_osd_message_t`.
 */
mxr_result_t mxr_osd_message(const mxr_remote_t *remote, mxr_uid_t uid, mxr_osd_message_t *out);

/**
 * Fills `out` with what a unit offers at each power save level, as its last
 * status report carried it.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the unit has reported its status.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_unit_power_save_t`.
 */
mxr_result_t mxr_unit_power_save(const mxr_remote_t *remote,
                                 mxr_uid_t uid,
                                 mxr_unit_power_save_t *out);

/**
 * Fills `out` with the PTP state a OneIP device last reported about itself.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported one, and while
 * it has none to report: no PTP on its video processor, or in power save. A
 * change is announced through `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_ptp_t`.
 */
mxr_result_t mxr_v2ip_ptp(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_ptp_t *out);

/**
 * Fills `out` with the test card a OneIP sink last reported.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the sink has answered
 * `mxr_request_v2ip_testcard()` or a change. A change is announced through
 * `on_device_update`.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `mxr_v2ip_testcard_t`.
 */
mxr_result_t mxr_v2ip_testcard(const mxr_remote_t *remote, mxr_uid_t uid, mxr_v2ip_testcard_t *out);

/**
 * Fills `out` with the window a sink is told to show.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_tiling_config_t`].
 */
mxr_result_t mxr_v2ip_tiling(const mxr_remote_t *remote, mxr_uid_t uid, mxr_tiling_config_t *out);

/**
 * Fills `out` with what a multiviewer reports about itself.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_multiviewer_status_t`].
 */
mxr_result_t mxr_multiviewer_status(const mxr_remote_t *remote,
                                    mxr_uid_t uid,
                                    mxr_multiviewer_status_t *out);

/**
 * Fills `out` with a ProAmp8's Dolby settings.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_dolby_settings_t`].
 */
mxr_result_t mxr_dolby_settings(const mxr_remote_t *remote,
                                mxr_uid_t uid,
                                mxr_dolby_settings_t *out);

/**
 * Fills `out` with whether an amplifier restores its volumes on startup,
 * once it has reported its Dolby settings on protocol 0x39 or later.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable `bool`.
 */
mxr_result_t mxr_amp_volume_backup(const mxr_remote_t *remote, mxr_uid_t uid, bool *out);

/**
 * Fills `out` with a source bay's remote-control configuration.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * [`mxr_rc_settings_t`].
 */
mxr_result_t mxr_rc_settings(const mxr_remote_t *remote, mxr_uid_t uid, mxr_rc_settings_t *out);

/**
 * Writes the streams a device's source bays advertise, and returns how many
 * there are.
 *
 * Returns the full count even when it exceeds `cap`, so calling with `cap`
 * zero sizes the buffer.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_stream_sources_t`].
 */
size_t mxr_v2ip_sources(const mxr_remote_t *remote,
                        mxr_uid_t uid,
                        mxr_stream_sources_t *out,
                        size_t cap);

/**
 * Writes a device's network ports, and returns how many there are.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_network_port_t`].
 */
size_t mxr_network_status(const mxr_remote_t *remote,
                          mxr_uid_t uid,
                          mxr_network_port_t *out,
                          size_t cap);

/**
 * Writes a device's view of the mesh topology, and returns how many entries
 * there are.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_topology_entry_t`].
 */
size_t mxr_topology(const mxr_remote_t *remote,
                    mxr_uid_t uid,
                    mxr_topology_entry_t *out,
                    size_t cap);

/**
 * Writes the firmware versions a device reports, and returns how many there
 * are.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_firmware_version_t`].
 */
size_t mxr_device_firmware(const mxr_remote_t *remote,
                           mxr_uid_t uid,
                           mxr_firmware_version_t *out,
                           size_t cap);

/**
 * Writes a device's audio endpoints, in the order it reported them, and
 * returns how many there are.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable [`mxr_audio_endpoint_t`].
 */
size_t mxr_audio_endpoints(const mxr_remote_t *remote,
                           mxr_uid_t uid,
                           mxr_audio_endpoint_t *out,
                           size_t cap);

/**
 * Fills `out` with the state an audio endpoint reports, on the bits of its
 * features: `MXR_AUDIO_MUTE` while it is muted, `MXR_AUDIO_TRIGGER` while
 * its trigger is active, and `MXR_AUDIO_AUDIO_LOCK` while its source is
 * locked. Beside `mxr_audio_endpoint_t` rather than in it, so that struct
 * keeps its size.
 *
 * Reports `MXR_ERR_NOT_REPORTED` until the device has reported its audio
 * endpoints, and `MXR_ERR_NOT_FOUND` for an endpoint it did not report.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` points at a writable
 * `uint32_t`.
 */
mxr_result_t mxr_audio_endpoint_status(const mxr_remote_t *remote,
                                       mxr_uid_t uid,
                                       uint8_t endpoint,
                                       uint32_t *out);

/**
 * Writes the endpoints hanging off one audio endpoint, and returns how many
 * there are.
 *
 * # Safety
 *
 * `remote` is null or a live handle, and `out` is null or points at `cap`
 * writable bytes.
 */
size_t mxr_audio_endpoint_children(const mxr_remote_t *remote,
                                   mxr_uid_t uid,
                                   uint8_t endpoint,
                                   uint8_t *out,
                                   size_t cap);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* MX_REMOTE_H */
