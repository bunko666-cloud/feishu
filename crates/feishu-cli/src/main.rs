use clap::{Parser, Subcommand};
use feishu_core::{
    debt::{bond_pricing, bond_ytm, revolver_cost},
    fixed::Fixed,
    fx::{fx_exposure_matrix, fx_forward_pv, fx_stress_var, hedge_effectiveness},
    lease::ifrs16_schedule,
    liquidity::{cashflow_13w, liquidity_ratios, working_capital_ccc},
    model::{
        FxPositionInput, FxShockScenarioInput, IntercompanyInvoiceInput, NotionalBalanceInput,
        PoolAccountInput, RevolverDrawInput,
    },
    pooling::{cash_pool_zba, intercompany_netting, notional_pool_interest},
    VERSION,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "feishu",
    version = VERSION,
    about = "Taiwan Giant Flying Squirrel (feishu) — Pure-Rust Corporate Treasury CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Version,
    Cashflow13w {
        #[arg(long)]
        opening_cash: String,
        #[arg(long)]
        inflows: String,
        #[arg(long)]
        outflows: String,
        #[arg(long)]
        min_cash_buffer: String,
    },
    WorkingCapitalCcc {
        #[arg(long)]
        inventory: String,
        #[arg(long)]
        ar: String,
        #[arg(long)]
        ap: String,
        #[arg(long)]
        cogs: String,
        #[arg(long)]
        revenue: String,
        #[arg(long)]
        period_days: String,
    },
    LiquidityRatios {
        #[arg(long)]
        cash: String,
        #[arg(long)]
        marketable_sec: String,
        #[arg(long)]
        ar: String,
        #[arg(long)]
        current_assets: String,
        #[arg(long)]
        current_liabilities: String,
        #[arg(long)]
        daily_burn: String,
    },
    CashPoolZba {
        #[arg(long)]
        accounts: String,
        #[arg(long)]
        master_account: String,
        #[arg(long)]
        target_balance: String,
    },
    IntercompanyNetting {
        #[arg(long)]
        invoices: String,
        #[arg(long)]
        fx_rates: String,
        #[arg(long)]
        base_currency: String,
    },
    NotionalPoolInterest {
        #[arg(long)]
        balances: String,
        #[arg(long)]
        credit_rate: String,
        #[arg(long)]
        debit_rate: String,
        #[arg(long)]
        pool_credit_rate: String,
        #[arg(long)]
        pool_debit_rate: String,
        #[arg(long)]
        days: String,
    },
    FxExposureMatrix {
        #[arg(long)]
        positions: String,
        #[arg(long)]
        spot_rates: String,
        #[arg(long)]
        base_currency: String,
    },
    FxForwardPv {
        #[arg(long)]
        notional: String,
        #[arg(long)]
        spot_rate: String,
        #[arg(long)]
        forward_rate: String,
        #[arg(long)]
        domestic_rate: String,
        #[arg(long)]
        foreign_rate: String,
        #[arg(long)]
        tenor_days: String,
        #[arg(long)]
        direction: String,
    },
    HedgeEffectiveness {
        #[arg(long)]
        hedged_changes: String,
        #[arg(long)]
        hedging_changes: String,
    },
    FxStressVar {
        #[arg(long)]
        exposures: String,
        #[arg(long)]
        shocks: String,
    },
    BondPricing {
        #[arg(long)]
        face_value: String,
        #[arg(long)]
        coupon_rate: String,
        #[arg(long)]
        ytm: String,
        #[arg(long)]
        periods: i32,
        #[arg(long)]
        freq: i32,
    },
    BondYtm {
        #[arg(long)]
        face_value: String,
        #[arg(long)]
        coupon_rate: String,
        #[arg(long)]
        market_price: String,
        #[arg(long)]
        periods: i32,
        #[arg(long)]
        freq: i32,
    },
    RevolverCost {
        #[arg(long)]
        credit_limit: String,
        #[arg(long)]
        draws: String,
        #[arg(long)]
        base_rate: String,
        #[arg(long)]
        spread: String,
        #[arg(long)]
        commitment_fee_rate: String,
        #[arg(long)]
        day_count: i32,
    },
    Ifrs16Schedule {
        #[arg(long)]
        payment: String,
        #[arg(long)]
        periods: i32,
        #[arg(long)]
        discount_rate: String,
        #[arg(long)]
        initial_direct_cost: String,
        #[arg(long)]
        lease_incentive: String,
        #[arg(long)]
        payment_timing: String,
    },
}

fn emit_json<T: Serialize>(val: &T) -> Result<(), String> {
    let s = serde_json::to_string(val).map_err(|e| e.to_string())?;
    println!("{}", s);
    Ok(())
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Commands::Version => {
            println!("{}", VERSION);
            Ok(())
        }
        Commands::Cashflow13w {
            opening_cash,
            inflows,
            outflows,
            min_cash_buffer,
        } => {
            let open = Fixed::parse_str(&opening_cash).map_err(|e| e.to_string())?;
            let inf: Vec<Fixed> = serde_json::from_str(&inflows).map_err(|e| e.to_string())?;
            let outf: Vec<Fixed> = serde_json::from_str(&outflows).map_err(|e| e.to_string())?;
            let buf = Fixed::parse_str(&min_cash_buffer).map_err(|e| e.to_string())?;
            let res = cashflow_13w(open, &inf, &outf, buf).map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::WorkingCapitalCcc {
            inventory,
            ar,
            ap,
            cogs,
            revenue,
            period_days,
        } => {
            let res = working_capital_ccc(
                Fixed::parse_str(&inventory).map_err(|e| e.to_string())?,
                Fixed::parse_str(&ar).map_err(|e| e.to_string())?,
                Fixed::parse_str(&ap).map_err(|e| e.to_string())?,
                Fixed::parse_str(&cogs).map_err(|e| e.to_string())?,
                Fixed::parse_str(&revenue).map_err(|e| e.to_string())?,
                Fixed::parse_str(&period_days).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::LiquidityRatios {
            cash,
            marketable_sec,
            ar,
            current_assets,
            current_liabilities,
            daily_burn,
        } => {
            let res = liquidity_ratios(
                Fixed::parse_str(&cash).map_err(|e| e.to_string())?,
                Fixed::parse_str(&marketable_sec).map_err(|e| e.to_string())?,
                Fixed::parse_str(&ar).map_err(|e| e.to_string())?,
                Fixed::parse_str(&current_assets).map_err(|e| e.to_string())?,
                Fixed::parse_str(&current_liabilities).map_err(|e| e.to_string())?,
                Fixed::parse_str(&daily_burn).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::CashPoolZba {
            accounts,
            master_account,
            target_balance,
        } => {
            let accts: Vec<PoolAccountInput> =
                serde_json::from_str(&accounts).map_err(|e| e.to_string())?;
            let target = Fixed::parse_str(&target_balance).map_err(|e| e.to_string())?;
            let res = cash_pool_zba(&accts, &master_account, target).map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::IntercompanyNetting {
            invoices,
            fx_rates,
            base_currency,
        } => {
            let invs: Vec<IntercompanyInvoiceInput> =
                serde_json::from_str(&invoices).map_err(|e| e.to_string())?;
            let rates: BTreeMap<String, Fixed> =
                serde_json::from_str(&fx_rates).map_err(|e| e.to_string())?;
            let res =
                intercompany_netting(&invs, &rates, &base_currency).map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::NotionalPoolInterest {
            balances,
            credit_rate,
            debit_rate,
            pool_credit_rate,
            pool_debit_rate,
            days,
        } => {
            let bals: Vec<NotionalBalanceInput> =
                serde_json::from_str(&balances).map_err(|e| e.to_string())?;
            let res = notional_pool_interest(
                &bals,
                Fixed::parse_str(&credit_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&debit_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&pool_credit_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&pool_debit_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&days).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::FxExposureMatrix {
            positions,
            spot_rates,
            base_currency,
        } => {
            let pos: Vec<FxPositionInput> =
                serde_json::from_str(&positions).map_err(|e| e.to_string())?;
            let rates: BTreeMap<String, Fixed> =
                serde_json::from_str(&spot_rates).map_err(|e| e.to_string())?;
            let res =
                fx_exposure_matrix(&pos, &rates, &base_currency).map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::FxForwardPv {
            notional,
            spot_rate,
            forward_rate,
            domestic_rate,
            foreign_rate,
            tenor_days,
            direction,
        } => {
            let res = fx_forward_pv(
                Fixed::parse_str(&notional).map_err(|e| e.to_string())?,
                Fixed::parse_str(&spot_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&forward_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&domestic_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&foreign_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&tenor_days).map_err(|e| e.to_string())?,
                &direction,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::HedgeEffectiveness {
            hedged_changes,
            hedging_changes,
        } => {
            let h: Vec<Fixed> =
                serde_json::from_str(&hedged_changes).map_err(|e| e.to_string())?;
            let g: Vec<Fixed> =
                serde_json::from_str(&hedging_changes).map_err(|e| e.to_string())?;
            let res = hedge_effectiveness(&h, &g).map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::FxStressVar { exposures, shocks } => {
            let exp: BTreeMap<String, Fixed> =
                serde_json::from_str(&exposures).map_err(|e| e.to_string())?;
            let sh: Vec<FxShockScenarioInput> =
                serde_json::from_str(&shocks).map_err(|e| e.to_string())?;
            let res = fx_stress_var(&exp, &sh).map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::BondPricing {
            face_value,
            coupon_rate,
            ytm,
            periods,
            freq,
        } => {
            let res = bond_pricing(
                Fixed::parse_str(&face_value).map_err(|e| e.to_string())?,
                Fixed::parse_str(&coupon_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&ytm).map_err(|e| e.to_string())?,
                periods,
                freq,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::BondYtm {
            face_value,
            coupon_rate,
            market_price,
            periods,
            freq,
        } => {
            let res = bond_ytm(
                Fixed::parse_str(&face_value).map_err(|e| e.to_string())?,
                Fixed::parse_str(&coupon_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&market_price).map_err(|e| e.to_string())?,
                periods,
                freq,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::RevolverCost {
            credit_limit,
            draws,
            base_rate,
            spread,
            commitment_fee_rate,
            day_count,
        } => {
            let d: Vec<RevolverDrawInput> =
                serde_json::from_str(&draws).map_err(|e| e.to_string())?;
            let res = revolver_cost(
                Fixed::parse_str(&credit_limit).map_err(|e| e.to_string())?,
                &d,
                Fixed::parse_str(&base_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&spread).map_err(|e| e.to_string())?,
                Fixed::parse_str(&commitment_fee_rate).map_err(|e| e.to_string())?,
                day_count,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
        Commands::Ifrs16Schedule {
            payment,
            periods,
            discount_rate,
            initial_direct_cost,
            lease_incentive,
            payment_timing,
        } => {
            let res = ifrs16_schedule(
                Fixed::parse_str(&payment).map_err(|e| e.to_string())?,
                periods,
                Fixed::parse_str(&discount_rate).map_err(|e| e.to_string())?,
                Fixed::parse_str(&initial_direct_cost).map_err(|e| e.to_string())?,
                Fixed::parse_str(&lease_incentive).map_err(|e| e.to_string())?,
                &payment_timing,
            )
            .map_err(|e| e.to_string())?;
            emit_json(&res)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_smoke_version() {
        let cli = Cli::parse_from(["feishu", "version"]);
        assert!(run(cli).is_ok());
    }
}
