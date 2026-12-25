using System.Buffers.Binary;

namespace Nearside.Core;

// Report IDs travel in the GATT Report Reference descriptor, never in the payload.
public sealed record HidAction(ReportId Id, byte[] Press, byte[]? Release)
{
    public static byte[] Idle(ReportId id) => new byte[id switch
    {
        ReportId.Mouse => 4,
        ReportId.Touch => 13,
        ReportId.Consumer => 2,
        ReportId.Keyboard => 8,
        _ => throw new ArgumentOutOfRangeException(nameof(id))
    }];

    public static HidAction Tap(TouchPoint point)
    {
        var press = Idle(ReportId.Touch);
        press[0] = 1;
        press[1] = 1;
        BinaryPrimitives.WriteUInt16LittleEndian(press.AsSpan(2), point.X);
        BinaryPrimitives.WriteUInt16LittleEndian(press.AsSpan(4), point.Y);
        press[^1] = 1;
        // The lifted contact still counts and must retain its last position.
        var lift = (byte[])press.Clone();
        lift[0] = 0;
        return new(ReportId.Touch, press, lift);
    }

    public static HidAction Click() => new(ReportId.Mouse, [1, 0, 0, 0], Idle(ReportId.Mouse));

    public static HidAction Move(int dx, int dy) =>
        new(ReportId.Mouse, [0, Delta(dx), Delta(dy), 0], null);

    private static byte Delta(int value) => unchecked((byte)Math.Clamp(value, -127, 127));

    // US hardware layout, Shift is the only forwarded modifier.
    public static HidAction? Key(int virtualKey, bool shift)
    {
        int usage = virtualKey switch
        {
            >= 'A' and <= 'Z' => virtualKey - 'A' + 4,
            >= '1' and <= '9' => virtualKey - '1' + 30,
            '0' => 39,
            0x0D => 40,
            0x08 => 42,
            0x20 => 44,
            0xBD => 45,
            0xBB => 46,
            0xDB => 47,
            0xDD => 48,
            0xDC => 49,
            0xBA => 51,
            0xDE => 52,
            0xC0 => 53,
            0xBC => 54,
            0xBE => 55,
            0xBF => 56,
            0x27 => 79,
            0x25 => 80,
            0x28 => 81,
            0x26 => 82,
            _ => 0
        };
        if (usage == 0)
            return null;

        var press = Idle(ReportId.Keyboard);
        press[0] = shift ? (byte)2 : (byte)0;
        press[2] = (byte)usage;
        return new(ReportId.Keyboard, press, Idle(ReportId.Keyboard));
    }
}
