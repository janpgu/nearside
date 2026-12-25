using Nearside.Core;

namespace Nearside.Tests;

public class InputSessionTests
{
    [Theory]
    [InlineData(false, true, true)]
    [InlineData(true, false, true)]
    [InlineData(true, true, false)]
    public async Task RejectsUnsafeInput(bool enabled, bool paired, bool focused)
    {
        var session = new InputSession(() => focused, _ => paired, (_, _) => throw new Exception());
        if (!enabled)
            session.Stop();
        await session.SendAsync(HidAction.Click());
        Assert.False(session.Enabled);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task StopDiscardsBacklogAndReleasesOnlyToOriginalPair(bool stillPaired)
    {
        var wait = new TaskCompletionSource();
        var sent = new List<byte>();
        bool paired = true;
        var session = new InputSession(() => true, _ => paired, (_, bytes) =>
        {
            sent.Add(bytes[0]);
            return wait.Task;
        });
        var click = session.SendAsync(HidAction.Click());
        await session.SendAsync(HidAction.Key('A', false)!);
        paired = stillPaired;
        session.Stop();
        wait.SetResult();
        await click;
        Assert.Equal<byte>(stillPaired ? [1, 0] : [1], sent);
        Assert.False(session.Busy);
    }

    [Fact]
    public async Task FocusLossReleasesHeldKeyAndDiscardsQueuedTyping()
    {
        var wait = new TaskCompletionSource();
        var sent = new List<byte[]>();
        bool focused = true;
        var session = new InputSession(() => focused, _ => true, (_, bytes) =>
        {
            sent.Add(bytes);
            return wait.Task;
        });

        var key = HidAction.Key('A', true)!;
        var first = session.SendAsync(key);
        await session.SendAsync(HidAction.Key('B', false)!);
        focused = false;
        wait.SetResult();
        await first;

        focused = true;
        await session.SendAsync(HidAction.Key('C', false)!);
        Assert.False(session.Enabled);
        Assert.Collection(sent,
            press => Assert.Equal(key.Press, press),
            release => Assert.Equal(new byte[8], release));
    }

    [Fact]
    public async Task SerializesStrokesAndDropsBusyMoves()
    {
        var wait = new TaskCompletionSource();
        var sent = new List<byte>();
        var session = new InputSession(() => true, _ => true, (_, bytes) =>
        {
            sent.Add(bytes[2]);
            return wait.Task;
        });
        var first = session.SendAsync(HidAction.Key('A', false)!);
        await session.SendAsync(HidAction.Move(1, 2));
        await session.SendAsync(HidAction.Key('B', false)!);
        Assert.Equal<byte>([4], sent);
        wait.SetResult();
        await first;
        Assert.Equal<byte>([4, 0, 5, 0], sent);
    }

    [Fact]
    public async Task NotificationFailureDisarmsSession()
    {
        var session = new InputSession(() => true, _ => true, (_, _) => throw new IOException());
        await Assert.ThrowsAsync<IOException>(() => session.SendAsync(HidAction.Click()));
        Assert.False(session.Enabled);
    }
}
