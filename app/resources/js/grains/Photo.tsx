import { Button } from '@astryxdesign/core/Button';
import { FileInput } from '@astryxdesign/core/FileInput';
import { HStack } from '@astryxdesign/core/HStack';
import { Slider } from '@astryxdesign/core/Slider';
import { VStack } from '@astryxdesign/core/VStack';
import { useEffect, useState } from 'react';

import { PHOTO, zone, type Brouillon, type Cadrage } from './donnees';
import { Visuel } from './Visuel';

const CENTRE: Cadrage = { zoom: 1, x: 0.5, y: 0.5 };

/** Découpe la photo au format commun. Un navigateur sans WebP rend du PNG, que le serveur accepte. */
function decouper(image: ImageBitmap, cadrage: Cadrage): string {
    const toile = document.createElement('canvas');
    toile.width = PHOTO.largeur;
    toile.height = PHOTO.hauteur;
    const z = zone(image.width, image.height, cadrage);
    toile.getContext('2d')?.drawImage(image, z.x, z.y, z.largeur, z.hauteur, 0, 0, PHOTO.largeur, PHOTO.hauteur);
    return toile.toDataURL('image/webp', 0.82);
}

interface Props {
    valeur: Brouillon;
    /** La photo déjà enregistrée. */
    enregistree: string | null;
    /** `null` retire la photo ; sans valeur, celle enregistrée ne change pas. */
    onChange: (image: string | null | undefined) => void;
}

/** Choisir et cadrer la photo du paquet. Rien ne part au serveur avant l'enregistrement. */
export function Photo({ valeur, enregistree, onChange }: Props) {
    const [fichier, setFichier] = useState<globalThis.File | null>(null);
    const [image, setImage] = useState<ImageBitmap | null>(null);
    const [cadrage, setCadrage] = useState(CENTRE);
    const [erreur, setErreur] = useState<string | null>(null);
    useEffect(() => () => image?.close(), [image]);

    async function choisir(choisi: globalThis.File | null) {
        setErreur(null);
        if (!choisi) {
            abandonner(undefined);
            return;
        }
        try {
            const lue = await createImageBitmap(choisi);
            setFichier(choisi);
            setImage(lue);
            setCadrage(CENTRE);
            onChange(decouper(lue, CENTRE));
        } catch {
            setErreur("Ce fichier n'est pas une image lisible.");
        }
    }
    function abandonner(photo: null | undefined) {
        setFichier(null);
        setImage(null);
        onChange(photo);
    }
    function cadrer(change: Partial<Cadrage>) {
        const nouveau = { ...cadrage, ...change };
        setCadrage(nouveau);
        if (image) onChange(decouper(image, nouveau));
    }

    const visible = valeur.image === undefined ? enregistree : valeur.image;
    const pourcent = (v: number) => `${Math.round(v * 100)} %`;
    return (
        <HStack gap={4} wrap="wrap">
            <VStack width={128}>
                <Visuel nom={valeur.name} photo={visible} torrefaction={valeur.roast} />
            </VStack>
            <VStack gap={3} width={240}>
                <FileInput
                    label="Photo du paquet"
                    accept="image/*"
                    value={fichier}
                    onChange={(f) => void choisir(Array.isArray(f) ? (f[0] ?? null) : f)}
                    placeholder={visible ? 'Changer la photo' : 'Choisir une photo'}
                    status={erreur ? { type: 'error', message: erreur } : undefined}
                    width="100%"
                />
                {image && (
                    <>
                        <Slider
                            label="Agrandissement"
                            min={1}
                            max={4}
                            step={0.05}
                            value={cadrage.zoom}
                            formatValue={pourcent}
                            onChange={(zoom: number) => cadrer({ zoom })}
                        />
                        <Slider
                            label="Position horizontale"
                            max={1}
                            step={0.01}
                            value={cadrage.x}
                            formatValue={pourcent}
                            onChange={(x: number) => cadrer({ x })}
                        />
                        <Slider
                            label="Position verticale"
                            max={1}
                            step={0.01}
                            value={cadrage.y}
                            formatValue={pourcent}
                            onChange={(y: number) => cadrer({ y })}
                        />
                    </>
                )}
                {visible && !image && <Button label="Retirer la photo" size="sm" onClick={() => abandonner(null)} />}
            </VStack>
        </HStack>
    );
}
