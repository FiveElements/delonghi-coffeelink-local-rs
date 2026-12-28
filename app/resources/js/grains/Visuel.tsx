import { AspectRatio } from '@astryxdesign/core/AspectRatio';
import { Card } from '@astryxdesign/core/Card';
import { Center } from '@astryxdesign/core/Center';
import { Text } from '@astryxdesign/core/Text';
import { useState } from 'react';

import { PHOTO, TORREFACTIONS } from './donnees';

const TAILLE = { height: 'var(--spacing-10)', width: 'auto' };
const CREMAS = ['claire', 'foncee', 'absente'];

/** Une illustration à côté d'un libellé qui dit déjà tout : absente, elle ne laisse pas de trou. */
function Illustration({ fichier }: { fichier: string }) {
    const [absente, setAbsente] = useState(false);
    if (absente) return null;
    const cacher = () => setAbsente(true);
    return <img src={`/grains/${fichier}.png`} alt="" style={TAILLE} loading="lazy" onError={cacher} />;
}

export const ImageTorrefaction = ({ niveau }: { niveau: number }) => (
    <Illustration fichier={`torrefaction-${niveau}`} />
);
export const ImageCrema = ({ reponse }: { reponse: number }) => (
    <Illustration fichier={`crema-${CREMAS[reponse - 1]}`} />
);

const initiales = (nom: string) =>
    nom
        .split(/\s+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((mot) => (Array.from(mot)[0] ?? '').toUpperCase())
        .join('') || '?';

interface Props {
    nom: string;
    photo: string | null;
    torrefaction: number | null;
}

/** La photo du paquet, sinon sa torréfaction, sinon ses initiales. */
export function Visuel({ nom, photo, torrefaction }: Props) {
    const [illisibles, setIllisibles] = useState<string[]>([]);
    const sources = [
        { src: photo, alt: `Paquet de ${nom}` },
        {
            src: torrefaction && `/grains/torrefaction-${torrefaction}.png`,
            alt: torrefaction ? `Torréfaction ${(TORREFACTIONS[torrefaction - 1] ?? 'inconnue').toLowerCase()}` : '',
        },
    ];
    const choisie = sources.find(({ src }) => src && !illisibles.includes(src));
    const { src, alt } = choisie ?? {};
    return (
        <Card variant="muted" padding={0}>
            <AspectRatio ratio={PHOTO.largeur / PHOTO.hauteur} fit="contain">
                {src ? (
                    <img src={src} alt={alt} onError={() => setIllisibles((liste) => [...liste, src])} />
                ) : (
                    <Center>
                        <Text type="display-3" color="secondary">
                            {initiales(nom)}
                        </Text>
                    </Center>
                )}
            </AspectRatio>
        </Card>
    );
}
