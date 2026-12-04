//! Tools for writing and computing mathematics from the terminal: TeX Live, Pandoc to
//! turn Markdown into LaTeX and PDF, what Neovim needs to show formulas as images,
//! SymPy with NumPy and matplotlib behind the `math` calculator, `qalc` with gnuplot for
//! its plots, Lean for formal proofs, and Okular as the default PDF viewer.
use crate::{
    Context, Footprint, Module, ModuleResult, Need, Package,
    support::{default_application_settings, set_default_application, verify_packages},
};

pub struct Math;

const PACKAGES: &[Package] = &[
    Package::TexliveBasic,
    Package::TexliveLatex,
    Package::TexliveLatexrecommended,
    Package::TexliveLatexextra,
    Package::TexliveFontsrecommended,
    Package::TexliveBinextra,
    Package::TexliveLangfrench,
    Package::TexliveMathscience,
    Package::Pandoc,
    // Neovim draws formulas through Snacks, which finds them with the LaTeX tree-sitter
    // parser and turns them into images with ImageMagick. No package carries a working
    // build of that parser, so nvim-treesitter builds it with this command line.
    Package::TreeSitterCli,
    Package::Imagemagick,
    // The runtimes module installs Python too; listing it keeps it while this module
    // stays.
    Package::Python,
    Package::PythonSympy,
    Package::PythonNumpy,
    Package::PythonMatplotlib,
    Package::Ipython,
    // Lean, through elan, which fetches the Lean version each project asks for.
    Package::ElanLean,
    Package::Libqalculate,
    Package::Gnuplot,
    Package::Okular,
];
const OKULAR: &str = "org.kde.okular.desktop";

fn pdf_types() -> Vec<String> {
    vec!["application/pdf".to_owned()]
}

impl Module for Math {
    fn name(&self) -> &'static str {
        "math"
    }

    fn needs(&self) -> &'static [Need] {
        &[Need::Hard("base"), Need::Hard("plasma-version")]
    }

    fn footprint(&self, _ctx: &Context) -> Footprint {
        Footprint {
            packages: PACKAGES.to_vec(),
            settings: default_application_settings(&pdf_types()),
        }
    }

    fn install(&self, ctx: &Context) -> ModuleResult {
        ctx.install_packages(PACKAGES)?;
        set_default_application(ctx, OKULAR, &pdf_types()).map_err(|error| {
            format!("could not make Okular the default PDF viewer: {error}").into()
        })
    }

    fn verify(&self, ctx: &Context) -> ModuleResult {
        verify_packages(ctx, PACKAGES)?;
        for setting in default_application_settings(&pdf_types()) {
            if setting.read(ctx)?.as_deref() != Some(OKULAR) {
                return Err(format!("Okular is not the default for {}", setting.describe()).into());
            }
        }
        Ok(())
    }

    fn remove(&self, _ctx: &Context) -> ModuleResult {
        Ok(())
    }
}
