using System.Globalization;
using Sujian.Core;

namespace Sujian.App.Services;

/// <summary>统计/作品/星图的纯展示格式化。所有数字来自 Core，缺失值用“—”，不伪造 0。</summary>
public static class DisplayFormat
{
    private static readonly CultureInfo Culture = CultureInfo.GetCultureInfo("zh-CN");

    public static string Number(ulong value) => value.ToString("N0", Culture);

    public static string Number(long value) => value.ToString("N0", Culture);

    public static string Number(ulong? value) => value.HasValue ? Number(value.Value) : "—";

    public static string Average(double? value)
    {
        if (!value.HasValue || double.IsNaN(value.Value) || double.IsInfinity(value.Value))
        {
            return "—";
        }

        var rounded = Math.Round(value.Value, 1, MidpointRounding.AwayFromZero);
        return rounded.ToString("0.#", Culture);
    }

    public static string Date(string? iso)
    {
        if (string.IsNullOrWhiteSpace(iso))
        {
            return string.Empty;
        }

        var parts = iso.Split('-');
        if (parts.Length != 3
            || !int.TryParse(parts[0], out var year)
            || !int.TryParse(parts[1], out var month)
            || !int.TryParse(parts[2], out var day))
        {
            return iso;
        }

        return $"{year}/{month}/{day}";
    }

    public static string DateRange(string? start, string? end)
    {
        var first = Date(start);
        var last = Date(end);
        if (first.Length == 0 && last.Length == 0)
        {
            return "—";
        }

        return $"{first} – {last}";
    }

    public static string DateRange(DateRangeDto? range) =>
        range is null ? "—" : DateRange(range.StartDate, range.EndDate);

    public static string Duration(ulong seconds)
    {
        var totalMinutes = (long)Math.Round(seconds / 60.0, MidpointRounding.AwayFromZero);
        var hours = totalMinutes / 60;
        var minutes = totalMinutes % 60;
        if (hours > 0)
        {
            return $"{hours} 时 {minutes} 分";
        }

        return $"{minutes} 分";
    }

    public static string SpeedPerHour(double? charsPerHour) =>
        charsPerHour.HasValue ? $"{Average(charsPerHour)} 字/时" : "—";

    public static string SpeedPerDay(double? charsPerDay) =>
        charsPerDay.HasValue ? $"{Average(charsPerDay)} 字/天" : "—";

    public static string EditedAt(string? iso)
    {
        if (string.IsNullOrWhiteSpace(iso))
        {
            return string.Empty;
        }

        return DateTimeOffset.TryParse(
            iso,
            CultureInfo.InvariantCulture,
            DateTimeStyles.AssumeLocal,
            out var parsed)
            ? parsed.ToLocalTime().ToString("yy/M/d HH:mm", Culture)
            : iso;
    }

    public static string EditedAt(ulong timestampMs)
    {
        if (timestampMs == 0)
        {
            return string.Empty;
        }

        try
        {
            return DateTimeOffset.FromUnixTimeMilliseconds((long)timestampMs)
                .ToLocalTime()
                .ToString("yy/M/d HH:mm", Culture);
        }
        catch (ArgumentOutOfRangeException)
        {
            return string.Empty;
        }
    }

    public static string HistoryScope(string? scope) => scope switch
    {
        "localEvents" => "本机记录",
        "syncedDevices" => "已同步设备记录",
        "partialSync" => "同步不完整",
        _ => string.Empty,
    };

    public static string TimeOfDay(DateTimeOffset value) => value.ToString("HH:mm", Culture);

    public static string PresetTitle(string? preset) => preset switch
    {
        "last7Days" => "近七天",
        "last30Days" => "近三十天",
        "last6Months" => "近半年",
        "custom" => "自选区间",
        "lifetime" => "生涯",
        _ => "时段",
    };

    public static bool IsPreset(string? preset) =>
        preset is "last7Days" or "last30Days" or "last6Months" or "custom" or "lifetime";
}
