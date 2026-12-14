import { describe, expect, it } from "vitest";
import { analyzePathEntries, confidenceLabel, filterApps, formatBytes, matchUpgrade, sortApps, type InstalledApp } from "./lib";

const app = (name: string, category: string, kb: number, date = "", sys = false): InstalledApp => ({
  id: name, name, version: "1.0", publisher: "Pub", install_date: date,
  estimated_size_kb: kb, install_location: "", uninstall_command: "",
  quiet_uninstall_command: "", display_icon: "", url: "", source: "HKLM",
  system_component: sys, category,
});

describe("formatBytes", () => {
  it("formats sizes", () => {
    expect(formatBytes(0)).toBe("—");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(4.36 * 1024 ** 3)).toContain("GB");
  });
});

describe("filter & sort", () => {
  const apps = [app("Docker Desktop", "开发工具", 100, "2026-01-01"), app("微信", "办公通讯", 500, "2026-02-01"), app("KB Update", "系统工具", 10, "", true)];
  it("filters category/query/system", () => {
    expect(filterApps(apps, "", "开发工具", false)).toHaveLength(1);
    expect(filterApps(apps, "docker", "全部", false)).toHaveLength(1);
    expect(filterApps(apps, "", "全部", false)).toHaveLength(2);
    expect(filterApps(apps, "", "全部", true)).toHaveLength(3);
  });
  it("sorts by size/date/name", () => {
    expect(sortApps(apps, "size")[0].name).toBe("微信");
    expect(sortApps(apps, "date")[0].name).toBe("微信");
    expect(sortApps([app("Zeta","其他",1),app("Alpha","其他",1)], "name")[0].name).toBe("Alpha");
  });
});

describe("winget match & confidence", () => {
  it("matches upgrade by normalized name", () => {
    const ups = [{ name: "Docker Desktop", id: "Docker.DockerDesktop", current: "4.34.2", available: "4.36.0", source: "winget" }];
    expect(matchUpgrade(app("Docker Desktop", "开发工具", 1), ups)?.available).toBe("4.36.0");
    expect(matchUpgrade(app("Other", "其他", 1), ups)).toBeUndefined();
  });
  it("labels confidence", () => {
    expect(confidenceLabel(0.92)).toBe("高置信");
    expect(confidenceLabel(0.7)).toBe("中置信");
    expect(confidenceLabel(0.35)).toBe("低置信");
  });
});

describe("PATH analysis", () => {
  it("expands vars, flags duplicates and missing", () => {
    const entries = analyzePathEntries("%JAVA_HOME%\\bin;C:\\Windows;c:\\windows\\;D:\\gone",
      { JAVA_HOME: "C:\\jdk21" }, (p) => !p.includes("gone"));
    expect(entries[0].expanded).toBe("C:\\jdk21\\bin");
    expect(entries[2].duplicate).toBe(true);
    expect(entries[3].exists).toBe(false);
  });
});
