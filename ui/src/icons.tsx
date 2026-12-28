import type { SVGProps } from "react";
import {
  Activity,
  AlertTriangle,
  AppWindow,
  ArrowLeft,
  ArrowUpRight,
  BarChart3,
  Bell,
  Blocks,
  Book,
  BookOpen,
  Bot,
  Box,
  Calculator,
  Camera,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  CircleDot,
  CircleHelp,
  Clipboard,
  Clock,
  Cloud,
  Code2,
  Coffee,
  Compass,
  Cpu,
  Database,
  LayoutDashboard,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  FileText,
  FlaskConical,
  Folder,
  FolderOpen,
  Gauge,
  Globe,
  Heart,
  Image,
  Info,
  KeyRound,
  Layers,
  Link,
  List,
  ListChecks,
  LoaderCircle,
  Lock,
  Mail,
  Map,
  MessageSquare,
  Minus,
  Monitor,
  Moon,
  MoreHorizontal,
  Music,
  NotebookPen,
  Package,
  Palette,
  Pencil,
  Play,
  Plus,
  Power,
  Puzzle,
  Radio,
  RefreshCw,
  Rocket,
  RotateCcw,
  Save,
  Search,
  Settings,
  Shield,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Square,
  Star,
  Sun,
  Terminal,
  Timer,
  Trash2,
  TriangleAlert,
  Unplug,
  Wrench,
  X,
  Zap,
  type LucideIcon,
} from "lucide-react";

export const ICONS: Record<string, LucideIcon> = {
  activity: Activity,
  alert: AlertTriangle,
  "app-window": AppWindow,
  "arrow-left": ArrowLeft,
  "arrow-up-right": ArrowUpRight,
  bell: Bell,
  blocks: Blocks,
  book: Book,
  "book-open": BookOpen,
  bot: Bot,
  box: Box,
  calculator: Calculator,
  camera: Camera,
  chart: BarChart3,
  check: Check,
  "check-circle": CheckCircle2,
  "chevron-down": ChevronDown,
  "chevron-right": ChevronRight,
  clock: Clock,
  cloud: Cloud,
  code: Code2,
  coffee: Coffee,
  compass: Compass,
  cpu: Cpu,
  database: Database,
  dashboard: LayoutDashboard,
  download: Download,
  "external-link": ExternalLink,
  eye: Eye,
  folder: Folder,
  "folder-open": FolderOpen,
  flask: FlaskConical,
  gauge: Gauge,
  globe: Globe,
  heart: Heart,
  image: Image,
  info: Info,
  key: KeyRound,
  layers: Layers,
  link: Link,
  list: List,
  "list-checks": ListChecks,
  lock: Lock,
  mail: Mail,
  map: Map,
  message: MessageSquare,
  monitor: Monitor,
  moon: Moon,
  more: MoreHorizontal,
  music: Music,
  "notebook-pen": NotebookPen,
  package: Package,
  palette: Palette,
  pencil: Pencil,
  play: Play,
  plus: Plus,
  power: Power,
  puzzle: Puzzle,
  radio: Radio,
  refresh: RefreshCw,
  rocket: Rocket,
  "rotate-ccw": RotateCcw,
  save: Save,
  search: Search,
  settings: Settings,
  shield: Shield,
  "shield-check": ShieldCheck,
  sliders: SlidersHorizontal,
  sparkles: Sparkles,
  star: Star,
  sun: Sun,
  terminal: Terminal,
  timer: Timer,
  "trash-2": Trash2,
  "triangle-alert": TriangleAlert,
  unplug: Unplug,
  wrench: Wrench,
  x: X,
  zap: Zap,
};

export {
  ArrowLeft,
  BookOpen,
  Check,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  CircleDot,
  CircleHelp,
  Download,
  Eye,
  EyeOff,
  ExternalLink,
  FolderOpen,
  Info,
  LoaderCircle,
  Minus,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  Search,
  Sparkles,
  Square,
  Trash2,
  TriangleAlert,
  X,
};

export function getIcon(name?: string | null): LucideIcon {
  if (name && ICONS[name]) return ICONS[name];
  return Package;
}

export function Icon({ name, size = 18, ...rest }: { name?: string | null; size?: number } & Omit<SVGProps<SVGSVGElement>, "name">) {
  const Component = getIcon(name);
  return <Component size={size} strokeWidth={1.9} {...rest} />;
}

export function BrandMark({ size = 30 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id="dopehub-mark" x1="2" y1="2" x2="30" y2="30" gradientUnits="userSpaceOnUse">
          <stop stopColor="#D7FF72" />
          <stop offset="1" stopColor="#72E6C1" />
        </linearGradient>
      </defs>
      <rect width="32" height="32" rx="9.5" fill="url(#dopehub-mark)" />
      <rect x="7" y="7" width="8" height="8" rx="2.4" fill="#0B0D12" />
      <rect x="17" y="7" width="8" height="8" rx="2.4" fill="#0B0D12" fillOpacity="0.48" />
      <rect x="7" y="17" width="8" height="8" rx="2.4" fill="#0B0D12" fillOpacity="0.48" />
      <rect x="17" y="17" width="8" height="8" rx="2.4" fill="#0B0D12" />
    </svg>
  );
}

export function GithubMark({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <path d="M12 .7a11.5 11.5 0 0 0-3.64 22.4c.58.1.79-.25.79-.56v-2c-3.2.7-3.88-1.36-3.88-1.36-.52-1.34-1.28-1.7-1.28-1.7-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.2 1.77 1.2 1.03 1.77 2.7 1.26 3.36.96.1-.75.4-1.26.73-1.55-2.56-.3-5.25-1.28-5.25-5.7 0-1.26.45-2.29 1.2-3.1-.12-.3-.52-1.48.11-3.07 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.78 0c2.2-1.5 3.17-1.18 3.17-1.18.63 1.6.23 2.78.11 3.07.75.81 1.2 1.84 1.2 3.1 0 4.43-2.7 5.4-5.27 5.69.42.36.79 1.07.79 2.16v3.2c0 .31.21.67.8.56A11.5 11.5 0 0 0 12 .7Z" />
    </svg>
  );
}

export function Dot({ status }: { status: string }) {
  return <span className={`status-dot status-${status}`} aria-hidden="true" />;
}
