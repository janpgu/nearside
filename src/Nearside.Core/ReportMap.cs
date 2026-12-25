// Adapted from IceScreenTouch, Copyright (c) 2026 Shin-plaster
// SPDX-License-Identifier: MIT — see THIRD-PARTY-NOTICES.txt

namespace Nearside.Core;

public enum ReportId : byte { Mouse = 1, Touch, Consumer, Keyboard }

public static class ReportMap
{
    public const int AxisMax = 10_000;

    private static readonly byte[] MouseDescriptor =
    [
        0x05, 0x01,        // Usage Page (Generic Desktop)
        0x09, 0x02,        // Usage (Mouse)
        0xA1, 0x01,        // Collection (Application)
        0x85, (byte)ReportId.Mouse, // Report ID (1)
        0x09, 0x01,        //   Usage (Pointer)
        0xA1, 0x00,        //   Collection (Physical)
        0x05, 0x09,        //     Usage Page (Button)
        0x19, 0x01,        //     Usage Minimum (1)
        0x29, 0x03,        //     Usage Maximum (3)
        0x15, 0x00,        //     Logical Minimum (0)
        0x25, 0x01,        //     Logical Maximum (1)
        0x95, 0x03,        //     Report Count (3)
        0x75, 0x01,        //     Report Size (1)
        0x81, 0x02,        //     Input (Data,Var,Abs)
        0x95, 0x01,        //     Report Count (1)
        0x75, 0x05,        //     Report Size (5)
        0x81, 0x03,        //     Input (Const,Var,Abs) - padding
        0x05, 0x01,        //     Usage Page (Generic Desktop)
        0x09, 0x30,        //     Usage (X)
        0x09, 0x31,        //     Usage (Y)
        0x09, 0x38,        //     Usage (Wheel)
        0x15, 0x81,        //     Logical Minimum (-127)
        0x25, 0x7F,        //     Logical Maximum (127)
        0x75, 0x08,        //     Report Size (8)
        0x95, 0x03,        //     Report Count (3)
        0x81, 0x06,        //     Input (Data,Var,Rel)
        0xC0,              //   End Collection
        0xC0,              // End Collection
    ];

    private static readonly byte[] FingerDescriptor =
    [
        0x05, 0x0D,        //   Usage Page (Digitizer)
        0x09, 0x22,        //   Usage (Finger)
        0xA1, 0x02,        //   Collection (Logical)
        0x09, 0x42,        //     Usage (Tip Switch)
        0x15, 0x00,        //     Logical Minimum (0)
        0x25, 0x01,        //     Logical Maximum (1)
        0x75, 0x01,        //     Report Size (1)
        0x95, 0x01,        //     Report Count (1)
        0x81, 0x02,        //     Input (Data,Var,Abs)
        0x75, 0x07,        //     Report Size (7)
        0x95, 0x01,        //     Report Count (1)
        0x81, 0x03,        //     Input (Const) - padding
        0x09, 0x51,        //     Usage (Contact Identifier)
        0x75, 0x08,        //     Report Size (8)
        0x95, 0x01,        //     Report Count (1)
        0x15, 0x00,        //     Logical Minimum (0)
        0x26, 0xFF, 0x00,  //     Logical Maximum (255)
        0x81, 0x02,        //     Input (Data,Var,Abs)
        0x05, 0x01,        //     Usage Page (Generic Desktop)
        0x09, 0x30,        //     Usage (X)
        0x15, 0x00,        //     Logical Minimum (0)
        0x26, AxisMax & 0xFF, (AxisMax >> 8) & 0xFF, // Logical Maximum (AxisMax)
        0x75, 0x10,        //     Report Size (16)
        0x95, 0x01,        //     Report Count (1)
        0x81, 0x02,        //     Input (Data,Var,Abs)
        0x09, 0x31,        //     Usage (Y)
        0x81, 0x02,        //     Input (Data,Var,Abs)
        0xC0,              //   End Collection
    ];

    private static readonly byte[] TouchHeader =
    [
        0x05, 0x0D,        // Usage Page (Digitizer)
        0x09, 0x04,        // Usage (Touch Screen)
        0xA1, 0x01,        // Collection (Application)
        0x85, (byte)ReportId.Touch, // Report ID (2)
    ];

    private static readonly byte[] TouchFooter =
    [
        0x05, 0x0D,        //   Usage Page (Digitizer)
        0x09, 0x54,        //   Usage (Contact Count)
        0x15, 0x00,        //   Logical Minimum (0)
        0x25, 2, // Logical Maximum
        0x75, 0x08,        //   Report Size (8)
        0x95, 0x01,        //   Report Count (1)
        0x81, 0x02,        //   Input (Data,Var,Abs)
        0xC0,              // End Collection
    ];

    // One consumer usage (16-bit array) per report: the key held down, 0 = released.
    private static readonly byte[] ConsumerDescriptor =
    [
        0x05, 0x0C,        // Usage Page (Consumer)
        0x09, 0x01,        // Usage (Consumer Control)
        0xA1, 0x01,        // Collection (Application)
        0x85, (byte)ReportId.Consumer, // Report ID (3)
        0x15, 0x00,        //   Logical Minimum (0)
        0x26, 0xFF, 0x03,  //   Logical Maximum (0x3FF)
        0x19, 0x00,        //   Usage Minimum (0)
        0x2A, 0xFF, 0x03,  //   Usage Maximum (0x3FF)
        0x75, 0x10,        //   Report Size (16)
        0x95, 0x01,        //   Report Count (1)
        0x81, 0x00,        //   Input (Data,Array,Abs)
        0xC0,              // End Collection
    ];

    // Six keyboard slots, no LED output report.
    private static readonly byte[] KeyboardDescriptor =
    [
        0x05, 0x01,        // Usage Page (Generic Desktop)
        0x09, 0x06,        // Usage (Keyboard)
        0xA1, 0x01,        // Collection (Application)
        0x85, (byte)ReportId.Keyboard, // Report ID (4)
        0x05, 0x07,        //   Usage Page (Keyboard/Keypad)
        0x19, 0xE0,        //   Usage Minimum (Left Control)
        0x29, 0xE7,        //   Usage Maximum (Right GUI)
        0x15, 0x00,        //   Logical Minimum (0)
        0x25, 0x01,        //   Logical Maximum (1)
        0x75, 0x01,        //   Report Size (1)
        0x95, 0x08,        //   Report Count (8)
        0x81, 0x02,        //   Input (Data,Var,Abs) - modifiers
        0x75, 0x08,        //   Report Size (8)
        0x95, 0x01,        //   Report Count (1)
        0x81, 0x01,        //   Input (Const) - reserved
        0x15, 0x00,        //   Logical Minimum (0)
        0x26, 0xFF, 0x00,  //   Logical Maximum (255)
        0x19, 0x00,        //   Usage Minimum (0)
        0x2A, 0xFF, 0x00,  //   Usage Maximum (255)
        0x75, 0x08,        //   Report Size (8)
        0x95, 6, // Report Count (6)
        0x81, 0x00,        //   Input (Data,Array,Abs) - keys
        0xC0,              // End Collection
    ];

    // Keep the entire v3 layout stable across pairings, including unused collections.
    public static ReadOnlySpan<byte> Descriptor => Map;

    private static readonly byte[] Map =
    [
        .. MouseDescriptor, .. TouchHeader, .. FingerDescriptor, .. FingerDescriptor,
        .. TouchFooter, .. ConsumerDescriptor, .. KeyboardDescriptor
    ];
}
