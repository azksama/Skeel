"use strict";

// SKILL.md and search response character counts from a local Skeel MCP run.
// Pinned upstream revisions and the measurement procedure are documented in DESIGN.md.
const skills = [
  {
    slug: "frontend-design",
    name: "Frontend Design",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/frontend-design/SKILL.md",
    query: "frontend design",
    hits: 5,
    searchChars: 1093,
    fileChars: 9363,
    color: "#73f5b8",
    icon: "M47 37 26 55 47 73M74 37 95 55 74 73M67 25 54 85"
  },
  {
    slug: "pdf",
    name: "PDF",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/pdf/SKILL.md",
    query: "merge pdf",
    hits: 5,
    searchChars: 1047,
    fileChars: 8021,
    color: "#ff9f87",
    icon: "M35 20H70L88 38V86H35ZM70 20V38H88M48 53H75M48 66H65"
  },
  {
    slug: "agent-browser",
    name: "Agent Browser",
    source: "https://github.com/vercel-labs/agent-browser/blob/e461e8e92fc8b90d1952259f52b0351045ee6594/skills/agent-browser/SKILL.md",
    query: "browser automation",
    hits: 5,
    searchChars: 960,
    fileChars: 3575,
    color: "#8acaff",
    icon: "M24 26H96V82H24ZM24 43H96M35 35H36M46 35H47M65 70 53 53 73 57 66 62Z"
  },
  {
    slug: "brainstorming",
    name: "Brainstorming",
    source: "https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/brainstorming/SKILL.md",
    query: "brainstorming",
    hits: 2,
    searchChars: 354,
    fileChars: 17707,
    color: "#ffd976",
    icon: "M48 69Q48 62 41 56C23 38 38 19 60 19S96 39 79 56Q72 62 72 69ZM49 79H71M55 89H65"
  },
  {
    slug: "xlsx",
    name: "Excel",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/xlsx/SKILL.md",
    query: "spreadsheet formulas",
    hits: 2,
    searchChars: 415,
    fileChars: 9718,
    color: "#9ce5a0",
    icon: "M24 24H95V85H24ZM24 43H95M24 64H95M48 24V85M72 24V85"
  },
  {
    slug: "vercel-react-best-practices",
    name: "React",
    source: "https://github.com/vercel-labs/agent-skills/blob/18e8440f8e9eebe072fe1617bf19af957e942a97/skills/react-best-practices/SKILL.md",
    query: "react performance",
    hits: 5,
    searchChars: 1105,
    fileChars: 7254,
    color: "#81deff",
    icon: "M24 76A38 38 0 1 1 96 76M60 67L80 41M38 52H41M59 36V40M52 78A10 10 0 1 1 71 78Z"
  },
  {
    slug: "skill-creator",
    name: "Skill Creator",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/skill-creator/SKILL.md",
    query: "create skill",
    hits: 5,
    searchChars: 1066,
    fileChars: 32987,
    color: "#c7afff",
    icon: "M59 16L68 44L96 53L68 62L59 90L50 62L22 53L50 44ZM87 18V34M79 26H95"
  },
  {
    slug: "pptx",
    name: "PowerPoint",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/pptx/SKILL.md",
    query: "presentation slides",
    hits: 1,
    searchChars: 213,
    fileChars: 28171,
    color: "#ffb175",
    icon: "M23 24H97V70H23ZM60 70V85M45 87H75M36 58L51 44L63 52L80 35"
  },
  {
    slug: "systematic-debugging",
    name: "Debugging",
    source: "https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/systematic-debugging/SKILL.md",
    query: "debugging",
    hits: 3,
    searchChars: 525,
    fileChars: 9512,
    color: "#edb0ff",
    icon: "M47 38V32A13 13 0 0 1 73 32V38M38 38H82V61A22 22 0 0 1 38 61ZM60 48V82M26 30L38 44M24 57H37M26 80L39 68M94 30L82 44M96 57H83M94 80L81 68"
  },
  {
    slug: "remotion-best-practices",
    name: "Remotion",
    source: "https://github.com/remotion-dev/skills/blob/f5a5c35113cc558a1cadb5c2c1201adbdba368e3/skills/remotion-best-practices/SKILL.md",
    query: "remotion video",
    hits: 2,
    searchChars: 323,
    fileChars: 5166,
    color: "#91b7ff",
    icon: "M25 24H95V85H25ZM52 39V71L77 55ZM25 39H35M25 54H35M25 69H35M85 39H95M85 54H95M85 69H95"
  },
  {
    slug: "mcp-builder",
    name: "MCP Builder",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/mcp-builder/SKILL.md",
    query: "mcp server",
    hits: 5,
    searchChars: 962,
    fileChars: 11092,
    color: "#8af0dd",
    icon: "M46 18V39M74 18V39M33 39H87V51A27 25 0 0 1 33 51ZM60 77V92"
  },
  {
    slug: "docx",
    name: "Word",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/docx/SKILL.md",
    query: "word document",
    hits: 5,
    searchChars: 1034,
    fileChars: 7443,
    color: "#9bcbff",
    icon: "M34 20H85V88H34ZM47 35H72M47 48H72M47 61H72M47 74H62"
  },
  {
    slug: "supabase-postgres-best-practices",
    name: "Postgres",
    source: "https://github.com/supabase/agent-skills/blob/c9be0e931b7930f7d02126d04774d904c381e7d7/skills/supabase-postgres-best-practices/SKILL.md",
    query: "postgres query",
    hits: 3,
    searchChars: 655,
    fileChars: 3229,
    color: "#8ad8eb",
    icon: "M27 32A33 12 0 1 0 93 32A33 12 0 1 0 27 32M27 32V78A33 12 0 0 0 93 78V32M27 55A33 12 0 0 0 93 55"
  },
  {
    slug: "web-design-guidelines",
    name: "Web Design",
    source: "https://github.com/vercel-labs/agent-skills/blob/18e8440f8e9eebe072fe1617bf19af957e942a97/skills/web-design-guidelines/SKILL.md",
    query: "web design guidelines",
    hits: 5,
    searchChars: 1072,
    fileChars: 2077,
    color: "#efb3db",
    icon: "M24 25H96V84H24ZM24 43H96M44 43V84M56 64L65 72 84 54"
  },
  {
    slug: "test-driven-development",
    name: "TDD",
    source: "https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/test-driven-development/SKILL.md",
    query: "test driven development",
    hits: 5,
    searchChars: 890,
    fileChars: 9556,
    color: "#f4cd85",
    icon: "M31 24H89V84H31ZM43 53L56 66 78 43"
  },
  {
    slug: "canvas-design",
    name: "Canvas Design",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/canvas-design/SKILL.md",
    query: "poster design",
    hits: 5,
    searchChars: 1093,
    fileChars: 11937,
    color: "#ffad99",
    icon: "M23 80L33 58 74 17 95 38 54 79 32 89ZM33 58L54 79M64 27L85 48"
  },
  {
    slug: "find-skills",
    name: "Find Skills",
    source: "https://github.com/vercel-labs/skills/blob/d39719a60cc463f507bec94c362b15b2bdd08a4e/skills/find-skills/SKILL.md",
    query: "find skills",
    hits: 5,
    searchChars: 948,
    fileChars: 6548,
    color: "#a2f1bd",
    icon: "M75 45A25 25 0 1 1 25 45A25 25 0 1 1 75 45M69 64L94 88M39 45H61M50 34V56"
  },
  {
    slug: "webapp-testing",
    name: "Webapp Testing",
    source: "https://github.com/anthropics/skills/blob/719bc4d770751e89b8937629f83a2f87bcdef070/skills/webapp-testing/SKILL.md",
    query: "webapp testing",
    hits: 5,
    searchChars: 1005,
    fileChars: 3861,
    color: "#bbbdff",
    icon: "M22 26H98V82H22ZM22 42H98M44 60L56 72 78 50"
  },
  {
    slug: "writing-plans",
    name: "Writing Plans",
    source: "https://github.com/obra/superpowers/blob/522986dabe61efd8bee711a6ffe30df679cf6195/skills/writing-plans/SKILL.md",
    query: "writing plans",
    hits: 5,
    searchChars: 966,
    fileChars: 10289,
    color: "#f8da88",
    icon: "M29 25L33 30 42 21M53 26H91M29 52L33 57 42 48M53 53H91M29 79L33 84 42 75M53 80H91"
  },
  {
    slug: "vercel-composition-patterns",
    name: "React Patterns",
    source: "https://github.com/vercel-labs/agent-skills/blob/18e8440f8e9eebe072fe1617bf19af957e942a97/skills/composition-patterns/SKILL.md",
    query: "react composition",
    hits: 5,
    searchChars: 973,
    fileChars: 2885,
    color: "#88e5f7",
    icon: "M59 16L96 35 59 54 22 35ZM22 54L59 73 96 54M22 72L59 91 96 72"
  }
];
