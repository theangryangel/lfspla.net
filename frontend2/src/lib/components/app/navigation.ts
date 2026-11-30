export const exploreLinks = [
  {
    label: "Drivers",
    href: "/drivers",
    description: "Records and driver profiles",
  },
  {
    label: "Teams",
    href: "/teams",
    description: "Teams and their drivers",
  },
  {
    label: "Vehicles",
    href: "/vehicles",
    description: "Cars and community mods",
  },
  {
    label: "Tracks",
    href: "/tracks",
    description: "Circuits and configurations",
  },
];

export const accountLinks = [
  {
    href: "/account/hotlaps",
    label: "My hotlaps",
    shortLabel: "My hotlaps",
    description: "All your hotlap submissions across every era.",
  },
  {
    href: "/account/personal",
    label: "Personal settings",
    shortLabel: "Settings",
    description: "Manage the preferences for your LFS account.",
  },
  {
    href: "/account/tokens",
    label: "Personal access tokens",
    shortLabel: "Access tokens",
    description:
      "Create credentials for tools that use the API on your behalf. Keep them private.",
  },
  {
    href: "/account/webhooks",
    label: "Webhooks",
    shortLabel: "Webhooks",
    description:
      "Choose which notifications to receive and where to send them.",
  },
] as const;
