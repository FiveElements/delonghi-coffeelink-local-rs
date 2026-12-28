import { AppShell } from '@astryxdesign/core/AppShell';
import { Banner } from '@astryxdesign/core/Banner';
import { Heading } from '@astryxdesign/core/Heading';
import { Section } from '@astryxdesign/core/Section';
import { Text } from '@astryxdesign/core/Text';
import { SideNav, SideNavHeading, SideNavItem, SideNavSection } from '@astryxdesign/core/SideNav';
import { VStack } from '@astryxdesign/core/VStack';
import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';

const PAGES = [
    {
        titre: 'Café',
        entrees: [
            { href: '/boissons', label: 'Boissons' },
            { href: '/grains', label: 'Grains' },
            { href: '/profils', label: 'Profils' },
        ],
    },
    {
        titre: 'Machine',
        entrees: [
            { href: '/', label: 'Pilotage' },
            { href: '/statistiques', label: 'Statistiques' },
            { href: '/reglages', label: 'Réglages' },
        ],
    },
    {
        titre: 'Serveur',
        entrees: [
            { href: '/machines', label: 'Machines' },
            { href: '/systeme', label: 'Système' },
            { href: '/mcp-tokens', label: 'Accès MCP' },
        ],
    },
];

interface Props {
    titre: string;
    description?: ReactNode;
    /** Voir `useEtat` : un écran figé doit se dire figé. */
    branche: boolean;
    children: ReactNode;
}

/** Ce que toutes les pages ont en commun. */
export function Cadre({ titre, description, branche, children }: Props) {
    const chemin = usePage().url.split('?')[0];
    const nav = (
        <SideNav header={<SideNavHeading heading="De'Longhi LAN" />}>
            {PAGES.map(({ titre, entrees }) => (
                <SideNavSection key={titre} title={titre}>
                    {entrees.map((p) => (
                        <SideNavItem key={p.href} {...p} as={Link} isSelected={p.href === chemin} />
                    ))}
                </SideNavSection>
            ))}
        </SideNav>
    );
    return (
        <AppShell sideNav={nav}>
            <Head title={titre} />
            <Section variant="transparent" padding={6}>
                <VStack gap={6}>
                    <VStack gap={1}>
                        <Heading level={1}>{titre}</Heading>
                        {description && <Text color="secondary">{description}</Text>}
                    </VStack>
                    {!branche && (
                        <Banner
                            status="warning"
                            title="Liaison avec le serveur perdue : cet écran n'est plus à jour."
                        />
                    )}
                    {children}
                </VStack>
            </Section>
        </AppShell>
    );
}
