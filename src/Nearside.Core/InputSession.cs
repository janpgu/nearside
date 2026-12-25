namespace Nearside.Core;

// One instance per explicit enable. All calls and continuations run on the UI thread.
public sealed class InputSession(Func<bool> focused, Func<ReportId, bool> paired,
    Func<ReportId, byte[], Task> notify)
{
    private readonly Queue<HidAction> pending = new();
    public bool Enabled { get; private set; } = true;
    public bool Busy { get; private set; }

    public void Stop()
    {
        Enabled = false;
        pending.Clear();
    }

    public async Task SendAsync(HidAction action)
    {
        if (!Enabled)
            return;
        if (!focused())
        {
            Stop();
            return;
        }
        // Never accumulate pointer drift or replay a long backlog over a slow link.
        if (Busy && action.Release is null)
            return;
        if (pending.Count >= 8)
        {
            Stop();
            throw new InvalidOperationException("Bluetooth input is backed up. Re-enable to retry.");
        }
        pending.Enqueue(action);
        if (Busy)
            return;

        Busy = true;
        try
        {
            while (pending.TryDequeue(out var next))
            {
                if (!focused() || !paired(next.Id))
                {
                    Stop();
                    return;
                }
                try
                {
                    await notify(next.Id, next.Press);
                    if (next.Id == ReportId.Touch)
                        await Task.Delay(25);
                }
                finally
                {
                    // Finish an in-flight press even on blur to prevent a stuck key or touch.
                    // Never route cleanup to a different or unpaired subscriber.
                    if (next.Release is not null && paired(next.Id))
                        await notify(next.Id, next.Release);
                }
            }
        }
        catch
        {
            Stop();
            throw;
        }
        finally
        {
            Busy = false;
        }
    }
}
